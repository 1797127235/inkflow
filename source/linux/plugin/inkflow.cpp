#include <fcitx/addonmanager.h>
#include <fcitx/addonfactory.h>
#include <fcitx/inputmethodengine.h>
#include <fcitx/instance.h>
#include <fcitx/inputcontext.h>
#include <fcitx/inputcontextmanager.h>
#include <fcitx/inputcontextproperty.h>
#include <fcitx/inputpanel.h>
#include <fcitx/candidatelist.h>
#include <fcitx/text.h>
#include <fcitx-utils/standardpaths.h>
#include <fcitx-utils/capabilityflags.h>
#include <fcitx-utils/dbus/servicewatcher.h>
#include <fcitx-utils/dbus/bus.h>
#include <fcitx-utils/event.h>
#include <fcitx-utils/unixfd.h>
#include <fcitx-module/dbus/dbus_public.h>
#include <fcitx-module/emoji/emoji_public.h>
#include <sys/mman.h>
#include <sys/socket.h>
#include <sys/wait.h>
#include <unistd.h>
#include <spawn.h>
#include <fcntl.h>
#include <dlfcn.h>
#include <charconv>
#include <algorithm>
#include <filesystem>
#include <functional>
#include <iostream>
#include <iomanip>
#include <memory>
#include <string>
#include <sstream>
#include <vector>
#include "../../core/input.h"
#include "shortcuts.h"
#include "applications.h"
#include "health.h"
#include <fcitx/surroundingtext.h>
#include <fcitx-utils/utf8.h>
#include <fcitx/action.h>
#include <fcitx/statusarea.h>
#include <fcitx/userinterfacemanager.h>
#include <array>
using namespace fcitx;
using std::string;
namespace {
constexpr auto path = "/org/gnome/Shell/Extensions/InkFlow";
constexpr auto iface = "org.gnome.Shell.Extensions.InkFlow";
constexpr auto control = "/org/fcitx/Fcitx5/InkFlow";
constexpr int slotsize = 1152 * 384 * 4 + 4096;
const bool trace = std::getenv("INKFLOW_PRIVATE_TEST") != nullptr;
void logTest(const string &s) {
    if (trace)
        std::cerr << "[InkFlow] " << s << '\n';
}
string basePath() {
    Dl_info info{};
    if (!dladdr((void *)&basePath, &info))
        return {};
    return std::filesystem::path(info.dli_fname).parent_path().parent_path().string();
}
struct State final : InputContextProperty {
    InkSession *core = nullptr;
    Applications::Choice choice;
    bool pathInput = false, tilde = false;
    bool numeric = false, url = false, prediction = false, history = false;
    uint64_t token = 0;
    uint32_t view = 0, offset = 0, selected = 0, count = 5, caret = 0, focusEnd = 0;
    bool hasNext = false;
    string raw, shown, pendingClosers;
    struct Recall {
        string keys, word;
        unsigned end = 0;
        uint64_t expires = 0;
        bool selecting = false;
    } recall;
    Rect preeditOrigin;
    double originScale = 0;
    bool originRelative = false;
    std::vector<string> rows;
    uint32_t tool = 0;
    struct SavedPage {
        std::vector<string> words;
        std::array<uint32_t, 9> actions;
        uint32_t selected;
    };
    std::unique_ptr<SavedPage> emoji;
    unsigned paging() const {
        if (emoji || prediction || rows.empty())
            return 0;
        return (offset ? 1u : 0u) | (hasNext ? 2u : 0u);
    }
    void restorePage() {
        if (!emoji)
            return;
        rows = std::move(emoji->words);
        selected = emoji->selected;
        actions = emoji->actions;
        emoji.reset();
    }
    bool custom = false, waiting = false, english = false, chinese = true;
    std::array<uint32_t, 9> actions{};
    KeySym tap = FcitxKey_None;
    uint64_t tapTime = 0, confirmUntil = 0;
    uint32_t confirmView = 0;
    std::unique_ptr<EventSourceTime> retire;
    void retireLater(Instance *inst) {
        if (!core)
            return;
        if (!retire)
            retire = inst->eventLoop().addTimeEvent(CLOCK_MONOTONIC, now(CLOCK_MONOTONIC), 1000,
                                                    [this](EventSourceTime *, uint64_t) {
                                                        ink_idle(core);
                                                        return true;
                                                    });
        retire->setNextInterval(30000000);
        retire->setOneShot();
    }
    void keep() {
        if (retire)
            retire->setEnabled(false);
    }
    ~State() override { ink_session_free(core); }
    void update(const InkFrame &frame) {
        emoji.reset();
        tool = frame.tool;
        token = frame.token;
        prediction = frame.prediction;
        url = frame.url;
        chinese = frame.chinese;
        std::copy_n(frame.actions, actions.size(), actions.begin());
        raw = frame.raw;
        shown = frame.display;
        caret = frame.caret;
        focusEnd = frame.focus_end;
        count = frame.page_size;
        offset = frame.offset;
        hasNext = frame.has_next;
        selected = frame.selected;
        rows.clear();
        for (uint32_t i = 0; i < frame.count; ++i)
            rows.emplace_back(frame.words[i]);
    }
    void clear() {
        tap = FcitxKey_None;
        confirmView = 0;
        recall = {};
        pathInput = tilde = numeric = url = prediction = history = false;
        ink_clear(core);
        emoji.reset();
        tool = 0;
        rows.clear();
        raw.clear();
        shown.clear();
        pendingClosers.clear();
        token = 0;
        offset = selected = view = caret = focusEnd = 0;
        hasNext = false;
        custom = waiting = false;
        preeditOrigin = Rect();
    }
};
struct Entry final : CandidateWord {
    std::function<void(InputContext *)> pick;
    Entry(string label, decltype(pick) cb)
        : CandidateWord(Text(std::move(label))), pick(std::move(cb)) {}
    void select(InputContext *ic) const override {
        auto cb = pick;
        cb(ic);
    }
};
// Fcitx owns the native window, but the decoder owns the page and its indices.
class PageList final : public CommonCandidateList {
    unsigned directions;
    std::function<void(unsigned)> turn;
  public:
    PageList(unsigned mask, std::function<void(unsigned)> cb)
        : directions(mask), turn(std::move(cb)) {}
    bool hasPrev() const override { return directions & 1; }
    bool hasNext() const override { return directions & 2; }
    bool usedNextBefore() const override { return hasPrev(); }
    // Publishing the new list may destroy this one before the callback returns.
    void prev() override {
        if (hasPrev()) {
            auto cb = turn;
            cb(INK_PREV);
        }
    }
    void next() override {
        if (hasNext()) {
            auto cb = turn;
            cb(INK_NEXT);
        }
    }
};
bool secret(InputContext *ic) {
    auto f = ic->capabilityFlags();
    return f.test(CapabilityFlag::Password) || f.test(CapabilityFlag::Sensitive) ||
           f.test(CapabilityFlag::Disable);
}
Applications::Field fieldFor(InputContext *ic) {
    using Field = Applications::Field;
    using F = CapabilityFlag;
    auto flags = ic->capabilityFlags();
    if (secret(ic))
        return Field::Private;
    if (flags.test(F::Digit) || flags.test(F::Number) || flags.test(F::Dialable) ||
        flags.test(F::Date) || flags.test(F::Time))
        return Field::Number;
    if (flags.test(F::Email) || flags.test(F::Url))
        return Field::Address;
    return flags.test(F::Terminal) ? Field::Terminal : Field::Text;
}
bool saveModes(const string &text) {
    return StandardPaths::global().safeSave(
        StandardPathsType::Data, "inkflow-studio/modes.conf",
        [&](int fd) { return ::write(fd, text.data(), text.size()) == (ssize_t)text.size(); });
}
class Engine final : public InputMethodEngineV3 {
    Instance *inst;
    Shortcuts shortcuts;
    string base = basePath();
    Applications applications{base};
    const char *tr(const char *cn, const char *tw, const char *en) const {
        return applications.tr(cn, tw, en);
    }
    bool privateMode = false;
    std::unique_ptr<InkRuntime, decltype(&ink_runtime_free)> runtime{
        ink_runtime_new((base + "/resources").c_str(), base.c_str(), (base + "-user").c_str()),
        ink_runtime_free};
    SimpleInputContextPropertyFactory<State> props;
    TrackableObjectReference<InputContext> active;
    std::vector<std::unique_ptr<HandlerTableEntry<EventHandler>>> watches;
    dbus::Bus *bus = nullptr;
    std::unique_ptr<dbus::ServiceWatcher> watcher;
    std::unique_ptr<dbus::ServiceWatcherEntry> watchShell;
    std::unique_ptr<dbus::Slot> object, binding, frame;
    string shell, renderer = "auto", backend = "native";
    struct Prepared {
        string backend;
        pid_t pid = -1;
        UnixFD socket, pool;
        std::unique_ptr<EventSourceIO> io;
        bool ready = false;
    };
    std::unique_ptr<Prepared> pending;
    std::unique_ptr<EventSourceTime> handover;
    uint32_t counter = 0, rendering = 0, uploading = 0, current = 0, queued = 0, lastRequested = 0;
    bool workerReady = false, bound = false, bindingNow = false;
    Health health;
    uint64_t lastBind = 0, keyTime = 0, frameTime = 0, lastRestart = 0;
    uint32_t timedView = 0, backoff = 0, feedbackView = 0;
    bool recovering = false;
    pid_t pid = -1;
    UnixFD socket, pool;
    std::unique_ptr<EventSourceIO> io;
    std::unique_ptr<EventSourceTime> deadline, idle, retry, startup, reap, resume, rebind;
    std::vector<pid_t> exiting;
    State *state(InputContext *ic) { return ic->propertyFor(&props); }
    bool valid(InputContext *ic) {
        return ic && active.get() == ic && ic->hasFocus() && !secret(ic) &&
               inst->inputMethod(ic) == "inkflow";
    }
    bool canDraw(InputContext *ic) {
        return renderer != "native" && !recovering && bound && workerReady && valid(ic) &&
               !state(ic)->choice.nativePanel && ic->cursorRect().height() > 0 &&
               ic->capabilityFlags().test(CapabilityFlag::Preedit);
    }
    bool writeWorker(const string &str) {
        return socket.fd() >= 0 && send(socket.fd(), str.data(), str.size(),
                                        MSG_NOSIGNAL | MSG_DONTWAIT) == (ssize_t)str.size();
    }
    static void arm(EventSourceTime *timer, uint64_t us) {
        timer->setNextInterval(us);
        timer->setOneShot();
    }
    void hide(uint32_t committed = 0) {
        timedView = 0;
        if (!recovering)
            arm(idle.get(), 30000000);
        queued = current = lastRequested = 0;
        if (deadline)
            deadline->setEnabled(false);
        if (bound && !shell.empty()) {
            // Keep Hide unconditional so older extensions also dismiss the page.
            if (committed && committed == feedbackView) {
                auto finish = bus->createMethodCall(shell.c_str(), path, iface, "Commit");
                finish << committed;
                finish.send();
            }
            feedbackView = 0;
            auto m = bus->createMethodCall(shell.c_str(), path, iface, "Hide");
            m.send();
        }
        if (workerReady)
            writeWorker("H");
    }
    // Leave preedit strictly for the spelling. While Rune or the caret is
    // unavailable, Fcitx owns the candidate list. Reclaim only the latest
    // focused view, outside the cursor and D-Bus callbacks.
    void resumePanel() {
        auto *ic = active.get();
        if (!canDraw(ic))
            return;
        auto *s = state(ic);
        if (!s->waiting || !s->view || s->rows.empty())
            return;
        const auto view = s->view;
        auto ref = ic->watch();
        s->waiting = false;
        ic->inputPanel().setCandidateList(nullptr);
        ic->updateUserInterface(UserInterfaceComponent::InputPanel, true);
        if (ref.get() && valid(ic) && state(ic)->view == view)
            publish(ic);
    }
    void retryBind() {
        auto *ic = active.get();
        if (!bound && workerReady && !recovering && !shell.empty() && valid(ic) &&
            state(ic)->waiting && !rebind->isEnabled())
            arm(rebind.get(), 1600000);
    }
    void fallback(bool transient = true) {
        auto *ic = active.get();
        hide();
        if (!valid(ic))
            return;
        auto *s = state(ic);
        if (!s->custom)
            return;
        s->waiting = transient;
        s->custom = false;
        ic->inputPanel().setCustomInputPanelCallback(nullptr);
        auto ref = ic->watch();
        ic->updatePreedit();
        if (!ref.get() || !valid(ic))
            return;
        ic->updateUserInterface(UserInterfaceComponent::InputPanel);
        health.fallback++;
        logTest("standard fallback");
    }
    // Disable the source inside its callback, destroy it on the next event-loop turn.
    void recover(bool manual = false) {
        if (recovering)
            return;
        recovering = true;
        if (io)
            io->setEnabled(false);
        startup->setEnabled(false);
        fallback();
        bound = workerReady = false;
        if (!manual)
            ++health.failures;
        unsigned delay = manual ? 1u : (250000u << std::min(5u, backoff++));
        arm(retry.get(), delay);
    }
    void rest() {
        auto *ic = active.get();
        if (ic) {
            auto *s = state(ic);
            if (!s->raw.empty() || s->prediction || !s->pendingClosers.empty() || s->custom)
                return;
            ink_idle(s->core);
        }
        // Keep the compiled theme, device and Shell binding warm. Release
        // only scratch storage after a full idle interval.
        if (workerReady && !recovering && !rendering && !uploading && !queued)
            writeWorker("I");
        logTest("idle caches released");
    }
    void retire(pid_t child, bool graceful) {
        if (child > 0 && waitpid(child, nullptr, WNOHANG) == 0) {
            if (!graceful)
                kill(child, SIGKILL);
            exiting.push_back(child);
            arm(reap.get(), 100000);
        }
    }
    void discardPending() {
        if (!pending)
            return;
        handover->setEnabled(false);
        retire(pending->pid, false);
        pending.reset();
    }
    void dropWorker(bool idleExit = false) {
        discardPending();
        if (bound && !shell.empty()) {
            auto release = bus->createMethodCall(shell.c_str(), path, iface, "Release");
            release.send();
        }
        // A healthy idle panel exits on socket EOF; only force termination on
        // a fault, a pending GPU command, or plugin unload.
        const bool graceful = idleExit && workerReady && !rendering;
        startup->setEnabled(false);
        rebind->setEnabled(false);
        io.reset();
        socket.give(-1);
        pool.give(-1);
        workerReady = false;
        bound = false;
        bindingNow = false;
        lastBind = 0;
        rendering = uploading = queued = current = lastRequested = 0;
        frame.reset();
        binding.reset();
        retire(pid, graceful);
        pid = -1;
        backend = "native";
    }
    // A mode switch happens between compositions. Hide the previous
    // surface and cancel its outstanding callbacks before changing backends.
    void syncRenderer() {
        auto next = applications.renderer();
        if (next == renderer)
            return;
        hide();
        retry->setEnabled(false);
        recovering = false;
        backoff = 0;
        dropWorker(true);
        renderer = next;
        start();
    }
    void start() {
        if (renderer == "native" || recovering || pid > 0 || !bus || shell.empty())
            return;
        if (!idle->isEnabled())
            arm(idle.get(), 30000000);
        const char *mode = renderer == "auto" ? "--auto" :
                           renderer == "cpu" ? "--static" : nullptr;
        if (!spawn(mode, pid, socket, pool))
            return recover();
        backend = renderer == "gpu" ? "gpu" : "cpu";
        arm(startup.get(), 8000000);
        logTest("worker spawned");
        listenWorker();
    }
    bool spawn(const char *mode, pid_t &pid, UnixFD &socket, UnixFD &pool) {
        int fd = memfd_create("inkflow", MFD_CLOEXEC | MFD_ALLOW_SEALING);
        if (fd < 0)
            return false;
        pool = UnixFD::own(fd);
        if (ftruncate(fd, slotsize * 3) < 0 ||
            fcntl(fd, F_ADD_SEALS, F_SEAL_SHRINK | F_SEAL_GROW) < 0)
            return false;
        int fds[2];
        if (socketpair(AF_UNIX, SOCK_SEQPACKET | SOCK_CLOEXEC, 0, fds) < 0)
            return false;
        socket = UnixFD::own(fds[0]);
        UnixFD child = UnixFD::own(fds[1]);
        UnixFD ipc(child.fd(), 10), buf(fd, 10);
        posix_spawn_file_actions_t actions;
        posix_spawn_file_actions_init(&actions);
        posix_spawn_file_actions_adddup2(&actions, ipc.fd(), 3);
        posix_spawn_file_actions_adddup2(&actions, buf.fd(), 4);
        posix_spawn_file_actions_addclosefrom_np(&actions, 5);
        string exe = base + "/lib/inkflow-panel";
        auto *ic = active.get();
        string theme = valid(ic) ? state(ic)->choice.theme : "";
        char *argv[] = {exe.data(), const_cast<char *>("--fcitx-child"),
                        const_cast<char *>(mode), theme.data(), nullptr};
        int result = posix_spawn(&pid, exe.c_str(), &actions, nullptr, argv, environ);
        posix_spawn_file_actions_destroy(&actions);
        if (result) {
            pid = -1;
            return false;
        }
        return true;
    }
    // A new process lets the old graphics driver and its mappings go away
    // completely. It does not receive typed text or own Shell until READY.
    void prefer(const string &wanted) {
        if (renderer != "auto" || recovering || !workerReady)
            return;
        if (pending && wanted == pending->backend)
            return;
        discardPending();
        if (wanted == backend)
            return;
        auto next = std::make_unique<Prepared>();
        next->backend = wanted;
        if (!spawn(wanted == "cpu" ? "--prepare-cpu" : "--prepare-gpu",
                   next->pid, next->socket, next->pool))
            return;
        pending = std::move(next);
        pending->io = inst->eventLoop().addIOEvent(
            pending->socket.fd(), IOEventFlags{IOEventFlag::In, IOEventFlag::Hup, IOEventFlag::Err},
            [this](EventSourceIO *source, int fd, IOEventFlags) {
                char buf[32];
                const auto n = recv(fd, buf, sizeof buf, MSG_DONTWAIT);
                if (n < 0 && (errno == EINTR || errno == EAGAIN))
                    return true;
                pending->ready = n == 5 && string(buf, 5) == "READY";
                source->setEnabled(false);
                // Do not destroy an IO event source inside its own callback.
                arm(handover.get(), 1);
                return true;
            });
        arm(handover.get(), 8000000);
    }
    void swapReady() {
        if (!pending || !pending->ready || recovering || renderer != "auto") {
            discardPending();
            return;
        }
        auto next = std::move(pending);
        next->io.reset();
        auto *ic = active.get();
        if (valid(ic) && !state(ic)->rows.empty() && !state(ic)->choice.nativePanel) {
            // After Bind, resumePanel will publish only the newest focused page.
            state(ic)->waiting = true;
            state(ic)->custom = false;
            ic->inputPanel().setCustomInputPanelCallback(nullptr);
        }
        deadline->setEnabled(false);
        timedView = 0;
        dropWorker(true);
        pid = next->pid;
        socket = std::move(next->socket);
        pool = std::move(next->pool);
        backend = next->backend;
        listenWorker();
        receive("READY");
        if (workerReady)
            writeWorker("LIVE");
    }
    void listenWorker() {
        io = inst->eventLoop().addIOEvent(
            socket.fd(), IOEventFlags{IOEventFlag::In, IOEventFlag::Hup, IOEventFlag::Err},
            [this](EventSourceIO *, int fd, IOEventFlags) {
                char data[32768];
                ssize_t n = recv(fd, data, sizeof data, MSG_DONTWAIT);
                if (n <= 0) {
                    if (n < 0 && (errno == EINTR || errno == EAGAIN))
                        return true;
                    recover();
                    return true;
                }
                receive(string(data, n));
                return true;
            });
    }
    void bind() {
        if (recovering || !workerReady || shell.empty() || bound || bindingNow)
            return;
        if (now(CLOCK_MONOTONIC) - lastBind < 1500000)
            return;
        lastBind = now(CLOCK_MONOTONIC);
        auto m = bus->createMethodCall(shell.c_str(), path, iface, "Bind");
        string name = "/proc/self/fd/" + std::to_string(pool.fd());
        UnixFD fd = UnixFD::own(open(name.c_str(), O_RDONLY | O_CLOEXEC));
        if (fd.fd() < 0)
            return;
        m << fd;
        bindingNow = true;
        binding = m.callAsync(2000000, [this](dbus::Message &answer) {
            bindingNow = false;
            bound = !answer.isError() && answer.sender() == shell;
            logTest(bound ? "extension bound" : "bind unavailable " + answer.errorName());
            if (bound) {
                rebind->setEnabled(false);
                arm(resume.get(), 1);
            } else {
                retryBind();
            }
            return true;
        });
        if (!binding) {
            bindingNow = false;
            retryBind();
        }
    }
    // On GNOME's IBus path, a scrolling text view may report the end
    // of the unscrolled preedit, even beyond the monitor. Use the insertion
    // point for the current line, captured before updatePreedit(). Reset on
    // a wrap, coordinate change, commit, focus change or cancellation.
    Rect anchorRect(InputContext *ic) {
        auto r = ic->cursorRect();
        auto *s = state(ic);
        if (ic->frontendName() != "ibus" || s->raw.empty() || r.height() <= 0)
            return r;
        const bool relative = ic->capabilityFlags().test(CapabilityFlag::RelativeRect);
        auto &origin = s->preeditOrigin;
        if (origin.height() != r.height() || origin.top() != r.top() ||
            s->originScale != ic->scaleFactor() || s->originRelative != relative ||
            r.left() < origin.left()) {
            origin = r;
            s->originScale = ic->scaleFactor();
            s->originRelative = relative;
        }
        return origin;
    }
    void anchor(dbus::Message &m, InputContext *ic) {
        auto r = anchorRect(ic);
        m << int32_t(r.left()) << int32_t(r.top()) << int32_t(r.width()) << int32_t(r.height())
          << double(ic->scaleFactor())
          << bool(ic->capabilityFlags().test(CapabilityFlag::RelativeRect))
          << string(ic->frontendName());
    }
    void request(InputContext *ic) {
        if (!valid(ic))
            return;
        auto s = state(ic);
        if (!s->custom || s->view == lastRequested)
            return;
        if (!canDraw(ic)) {
            fallback();
            return;
        }
        // One in flight plus the newest composition. A stream of newer pages must
        // not keep pushing out the timeout of a stalled renderer.
        queued = lastRequested = s->view;
        current = 0;
        if (!deadline->isEnabled())
            arm(deadline.get(), 220000);
        pump();
    }
    void pump() {
        if (rendering || uploading || !queued || !bound)
            return;
        auto *ic = active.get();
        if (!valid(ic))
            return;
        auto *s = state(ic);
        if (!s->custom || s->view != queued)
            return;
        rendering = queued;
        queued = 0;
        if (!deadline->isEnabled())
            arm(deadline.get(), 220000);
        if (s->raw.size() > 2000 || s->raw.find_first_of("\t\r\n") != string::npos) {
            rendering = 0;
            fallback(false);
            return;
        }
        string cmd = "P\t" + std::to_string(rendering) + "\t" + std::to_string(rendering % 3) +
                     "\t" + std::to_string(s->selected) + "\t" +
                     std::to_string(s->offset / s->count + 1) + "\t" + s->choice.theme + "\t" + s->raw;
        for (const auto &w : s->rows) {
            if (w.find_first_of("\t\r\n") != string::npos || w.size() > 2000) {
                rendering = 0;
                fallback(false);
                return;
            }
            cmd += "\t" + w;
        }
        if (!writeWorker(cmd)) {
            rendering = 0;
            recover();
        }
    }
    void receive(const string &data) {
        if (data == "READY") {
            if (fcntl(pool.fd(), F_ADD_SEALS, F_SEAL_FUTURE_WRITE | F_SEAL_SEAL) < 0)
                return recover();
            startup->setEnabled(false);
            workerReady = true;
            logTest("renderer ready");
            bind();
            return;
        }
        if (data == "PREFER cpu" || data == "PREFER gpu") {
            prefer(data.substr(7));
            return;
        }
        if (data == "D") {
            auto *ic = active.get();
            if (valid(ic) && state(ic)->custom && !state(ic)->rows.empty()) {
                current = 0;
                publish(ic); // allocate a fresh view ID even when the spelling is unchanged
            }
            return;
        }
        std::istringstream in(data);
        char type;
        uint32_t seq;
        if (!(in >> type >> seq))
            return;
        auto *ic = active.get();
        if (type == 'T') {
            // An animation tick is never allowed to overtake a new input page.
            if (valid(ic) && state(ic)->custom && state(ic)->view == seq && !queued) {
                queued = seq;
                pump();
            }
            return;
        }
        if (type == 'K') {
            uint32_t i;
            if ((in >> i) && valid(ic) && seq == current && state(ic)->custom)
                choose(ic, seq, i);
            return;
        }
        if (recovering || rendering != seq)
            return;
        rendering = 0;
        if (queued)
            arm(deadline.get(), 220000);
        if (!valid(ic) || !bound || !state(ic)->custom || state(ic)->view != seq) {
            pump();
            return;
        }
        uint32_t slot, w;
        string boxes;
        if (type != 'R' || !(in >> slot >> w) || slot != seq % 3 || w == 0 || w > 1152 ||
            !std::getline(in, boxes)) {
            fallback(false);
            return;
        }
        auto m = bus->createMethodCall(shell.c_str(), path, iface, "Present");
        // Only native candidate capabilities travel to Shell, never dictionary data.
        auto brace = boxes.find('{');
        if (brace == string::npos) {
            fallback(false);
            return;
        }
        string mask = "\"actions\":[";
        for (auto value : state(ic)->actions)
            mask += std::to_string(value) + ",";
        mask.back() = ']';
        boxes.insert(brace + 1, mask + ",\"paging\":" + std::to_string(state(ic)->paging()) + ",");
        m << seq << slot << w << boxes;
        anchor(m, ic);
        uploading = seq;
        const bool feedback = boxes.find("\"finish\":[") != string::npos;
        frame = m.callAsync(400000, [this, seq, feedback](dbus::Message &reply) {
            uploading = 0;
            if (recovering)
                return true;
            if (queued)
                arm(deadline.get(), 220000);
            if (reply.isError() || reply.sender() != shell) {
                logTest("frame failure " + reply.errorName());
                bound = false;
                fallback();
                retryBind();
                return true;
            }
            auto *target = active.get();
            if (valid(target) && seq == state(target)->view && state(target)->custom) {
                current = seq;
                feedbackView = feedback ? seq : 0;
                deadline->setEnabled(false);
                backoff = 0;
                if (timedView == seq) {
                    auto elapsed = now(CLOCK_MONOTONIC) - frameTime;
                    health.frames.add(elapsed);
                    if (trace)
                        logTest("frame accepted " + std::to_string(seq) + " microseconds " +
                                std::to_string(elapsed));
                    timedView = 0;
                }
            }
            pump();
            return true;
        });
        if (!frame) {
            uploading = 0;
            fallback();
        }
    }
    void cancel(InputContext *ic) {
        if (active.get() == ic)
            hide();
        auto *s = state(ic);
        s->clear();
        ic->inputPanel().reset();
        if (ic->hasFocus()) {
            ic->updatePreedit();
            ic->updateUserInterface(UserInterfaceComponent::InputPanel);
        }
    }
    void publish(InputContext *ic, uint32_t committed = 0) {
        if (!valid(ic))
            return;
        State *s = state(ic);
        if (++counter == 0)
            ++counter;
        s->view = counter;
        auto &p = ic->inputPanel();
        p.reset();
        if (s->raw.empty())
            s->preeditOrigin = Rect();
        else
            anchorRect(ic);
        const auto &text = s->shown;
        auto flags = TextFormatFlags{TextFormatFlag::Underline, TextFormatFlag::DontCommit};
        Text t;
        if (s->caret < s->focusEnd && s->focusEnd <= text.size()) {
            t.append(text.substr(0, s->caret), flags);
            t.append(text.substr(s->caret, s->focusEnd - s->caret),
                     flags | TextFormatFlag::HighLight);
            t.append(text.substr(s->focusEnd), flags);
        } else {
            t.append(text, flags);
        }
        if (!s->pendingClosers.empty())
            t.append(s->pendingClosers, TextFormatFlag::DontCommit);
        t.setCursor(std::min<size_t>(s->caret, text.size()));
        // The old word stays in the document until a replacement is confirmed.
        if (s->recall.selecting)
            t = Text();
        if (ic->capabilityFlags().test(CapabilityFlag::Preedit))
            p.setClientPreedit(t);
        else
            p.setPreedit(t);
        if (!s->rows.empty()) {
            if (timedView)
                ++health.skipped;
            const bool draw = canDraw(ic);
            timedView = keyTime && draw ? s->view : 0;
            frameTime = keyTime;
            auto list = std::make_unique<PageList>(s->paging(), [this, v = s->view](unsigned key) {
                auto *target = active.get();
                if (valid(target) && state(target)->view == v && !state(target)->custom)
                    dispatch(target, key);
            });
            list->setSelectionKey({Key(FcitxKey_1), Key(FcitxKey_2), Key(FcitxKey_3),
                                   Key(FcitxKey_4), Key(FcitxKey_5), Key(FcitxKey_6),
                                   Key(FcitxKey_7), Key(FcitxKey_8), Key(FcitxKey_9)});
            list->setPageSize(s->count);
            for (uint32_t i = 0; i < s->rows.size(); ++i) {
                list->append<Entry>(s->rows[i], [this, v = s->view, i](InputContext *target) {
                    choose(target, v, i);
                });
            }
            list->setGlobalCursorIndex(s->selected);
            p.setCandidateList(std::move(list));
            s->waiting = !draw && renderer != "native" && !s->choice.nativePanel;
            if (draw) {
                s->custom = true;
                p.setCustomInputPanelCallback([this](InputContext *target) { request(target); });
            } else {
                if (s->custom)
                    hide();
                s->custom = false;
                retryBind();
            }
        } else {
            hide(committed);
            s->custom = s->waiting = false;
        }
        if (trace)
            logTest("page=" + std::to_string(s->view) + " rows=" + std::to_string(s->rows.size()) +
                    " custom=" + std::to_string(s->custom) +
                    " frontend=" + string(ic->frontendName()) +
                    " caretHeight=" + std::to_string(ic->cursorRect().height()));
        auto ref = ic->watch();
        ic->updatePreedit();
        if (ref.get() && valid(ic))
            ic->updateUserInterface(UserInterfaceComponent::InputPanel);
    }
    void applyMode(InputContext *ic, bool focus) {
        auto *s = state(ic);
        applications.reload();
        syncRenderer();
        auto c = applications.choose(ic->program(), fieldFor(ic));
        if (!focus && s->choice.generation == c.generation && s->choice.field == c.field &&
            s->choice.app == c.app)
            return;
        // A widget can reuse one IC for a URL box and a normal text area.
        // Never let pending text, a suggestion or the previous caret cross it.
        bool shown = !s->raw.empty() || s->prediction || !s->pendingClosers.empty();
        s->choice = std::move(c);
        if (s->core)
            ink_scene(s->core, s->choice.scene.c_str());
        s->english = s->choice.english;
        if (shown)
            cancel(ic);
        else
            s->clear();
        if (trace)
            logTest("field=" + std::to_string(int(s->choice.field)) + (s->english ? " EN" : " ZH"));
    }
    const SurroundingText *surrounding(InputContext *ic, State *s) const {
        if (privateMode || s->choice.field != Applications::Field::Text ||
            !ic->capabilityFlags().test(CapabilityFlag::SurroundingText))
            return nullptr;
        const auto &near = ic->surroundingText();
        if (!near.isValid() || near.cursor() != near.anchor() || near.text().size() > 32768 ||
            !utf8::validate(near.text()) || near.cursor() > utf8::length(near.text()))
            return nullptr;
        return &near;
    }
    void preceding(InputContext *ic, State *s) {
        if (!applications.context())
            return;
        const auto *near = surrounding(ic, s);
        if (!near || !near->cursor()) {
            ink_preceding(s->core, "");
            return;
        }
        const auto &text = near->text();
        const auto cur = near->cursor();
        auto start = utf8::nextNChar(text.begin(), cur > 64 ? cur - 64 : 0);
        auto end = utf8::nextNChar(start, std::min<unsigned int>(64, cur));
        auto previous = string(start, end);
        if (auto line = previous.find_last_of("\r\n"); line != string::npos)
            previous.erase(0, line + 1);
        ink_preceding(s->core, previous.c_str());
    }
    void rememberCommit(InputContext *ic, State *s, const string &word) {
        s->recall = {};
        if (!applications.reselect() || s->tool || s->url || s->prediction ||
            !s->pendingClosers.empty() || s->raw.empty() || s->raw.size() > 24 ||
            s->raw.find_first_not_of("abcdefghijklmnopqrstuvwxyz'") != string::npos ||
            word.empty() || word.size() > 72 ||
            std::find(s->rows.begin(), s->rows.end(), word) == s->rows.end())
            return;
        for (auto ch : utf8::MakeUTF8CharRange(word))
            if (ch < 0x3400 || ch > 0x9fff)
                return;
        if (const auto *near = surrounding(ic, s))
            s->recall = {s->raw, word, unsigned(near->cursor() + utf8::length(word)),
                         now(CLOCK_MONOTONIC) + 10000000, false};
    }
    bool matchesCommit(InputContext *ic, State *s) {
        const auto &r = s->recall;
        if (!applications.reselect() || r.word.empty() || now(CLOCK_MONOTONIC) > r.expires)
            return false;
        const auto *near = surrounding(ic, s);
        if (!near || near->cursor() != r.end)
            return false;
        const auto &text = near->text();
        const auto end = utf8::nextNChar(text.begin(), r.end) - text.begin();
        return std::string_view(text).substr(0, end).ends_with(r.word);
    }
    bool reopen(InputContext *ic, State *s) {
        if (!matchesCommit(ic, s)) {
            s->recall = {};
            inst->showCustomInputMethodInformation(ic, tr("当前无法重选", "目前無法重選", "Cannot reselect here"));
            return true;
        }
        // Rebuild through the same native decoder. Publish only the final page.
        ink_clear(s->core);
        InkFrame f{};
        for (unsigned char c : s->recall.keys) {
            if (ink_key(s->core, c, 0, 0, 0, &f) || !f.handled || *f.commit || f.diagnostic) {
                cancel(ic);
                return true;
            }
        }
        if (!f.count || f.tool || f.url || s->recall.keys != f.raw) {
            cancel(ic);
            return true;
        }
        s->recall.selecting = true;
        s->recall.expires = now(CLOCK_MONOTONIC) + 30000000;
        s->update(f);
        publish(ic);
        return true;
    }
    // A client with preedit but no cursor commits gets a provisional closer.
    // Accept it with Right, Tab or its own key. Never guess the caret position.
    bool pairField(InputContext *ic, State *s) const {
        return !privateMode && s->choice.paired &&
               s->choice.field == Applications::Field::Text &&
               (ic->capabilityFlags().test(CapabilityFlag::CommitStringWithCursor) ||
                ic->capabilityFlags().test(CapabilityFlag::Preedit));
    }
    static string closing(const string &text) {
        for (auto [open, close] : {std::pair{"（", "）"},
                                   {"【", "】"},
                                   {"〖", "〗"},
                                   {"《", "》"},
                                   {"〈", "〉"},
                                   {"“", "”"},
                                   {"‘", "’"},
                                   {"「", "」"},
                                   {"『", "』"}})
            if (text.ends_with(open))
                return close;
        return {};
    }
    static bool matchesCloser(uint32_t code, const string &right) {
        return (code == ')' && right == "）") ||
               (code == ']' && (right == "】" || right == "〗")) ||
               (code == '>' && (right == "》" || right == "〉")) ||
               (code == '"' && (right == "”" || right == "』")) ||
               ((code == 39 || code == '}') && (right == "’" || right == "」"));
    }
    bool stepOver(InputContext *ic, State *s, uint32_t code) {
        if (!s->chinese || !pairField(ic, s))
            return false;
        if (!s->pendingClosers.empty()) {
            auto close = s->pendingClosers.substr(0, utf8::nextNChar(s->pendingClosers.begin(), 1) -
                                                         s->pendingClosers.begin());
            if (code != INK_RIGHT && code != FcitxKey_Tab && !matchesCloser(code, close))
                return false;
            s->pendingClosers.erase(0, close.size());
            auto ref = ic->watch();
            ic->commitString(close);
            if (ref.get() && valid(ic))
                publish(ic);
            return true;
        }
        if (!ic->capabilityFlags().test(CapabilityFlag::CommitStringWithCursor) ||
            !ic->capabilityFlags().test(CapabilityFlag::SurroundingText))
            return false;
        const auto &near = ic->surroundingText();
        if (!near.isValid() || near.anchor() != near.cursor() || near.text().size() > 32768 ||
            !utf8::validate(near.text()) || near.cursor() >= utf8::length(near.text()))
            return false;
        auto start = utf8::nextNChar(near.text().begin(), near.cursor());
        if (!matchesCloser(code, string(start, utf8::nextNChar(start, 1))))
            return false;
        ic->forwardKey(Key(FcitxKey_Right));
        return true;
    }
    bool dispatch(InputContext *ic, uint32_t key, bool shift = false, uint32_t row = 0) {
        auto *s = state(ic);
        if (!s->core) {
            s->core = ink_session_new(runtime.get());
            ink_scene(s->core, s->choice.scene.c_str());
        }
        if (!s->core)
            return false;
        if (s->recall.selecting)
            applications.reload();
        if (s->recall.selecting && !matchesCommit(ic, s)) {
            cancel(ic);
            return true;
        }
        ink_private(s->core, privateMode);
        if (s->raw.empty() && key >= 'a' && key <= 'z')
            preceding(ic, s);
        if ((key >= 'a' && key <= 'z') || key == INK_QUICK ||
            (key >= INK_UNICODE && key <= INK_CHAIZI)) {
            arm(idle.get(), 30000000);
            start();
        }
        InkFrame frame{};
        const auto begin = now(CLOCK_MONOTONIC);
        int rc = ink_live_key(s->core, key, shift, s->token, row, &frame);
        health.keys.add(now(CLOCK_MONOTONIC) - begin);
        if (rc && rc != 5)
            ++health.errors;
        if (!rc && frame.diagnostic)
            ++health.errors;
        if (rc == 5) {
            if (key == INK_REPLACE)
                inst->showCustomInputMethodInformation(ic, tr("请选择完整候选", "請選擇完整候選", "Select a complete candidate"));
            return true;
        }
        if (rc != 0) {
            FCITX_ERROR() << "InkFlow input error " << rc;
            cancel(ic);
            return false;
        }
        if (frame.diagnostic == INK_PROFILE_UNAVAILABLE)
            FCITX_WARN() << "InkFlow personal profile unavailable, using default dictionary";
        else if (frame.diagnostic)
            FCITX_WARN() << "InkFlow engine diagnostic " << frame.diagnostic;
        if (key >= INK_PIN && key <= INK_LAST && (!frame.handled || frame.diagnostic)) {
            FCITX_WARN() << "InkFlow candidate operation unavailable or not persisted";
        }
        const string commit(frame.commit);
        // Never replace an entire previous commit with just a prefix.
        if (s->recall.selecting && ((*frame.raw && !commit.empty()) ||
                                    (!*frame.raw && commit.empty()))) {
            cancel(ic);
            return true;
        }
        if (s->recall.selecting && !commit.empty()) {
            const auto original = s->recall.word;
            const int count = utf8::length(original);
            auto ref = ic->watch();
            s->clear();
            if (commit != original && ref.get() && valid(ic)) {
                ic->deleteSurroundingText(-count, count);
                if (ref.get() && valid(ic))
                    ic->commitString(commit);
            }
            if (ref.get() && valid(ic) && !state(ic)->view)
                publish(ic);
            return true;
        }
        if (!commit.empty() && !*frame.raw)
            rememberCommit(ic, s, commit);
        if (s->raw.empty() || !commit.empty())
            s->preeditOrigin = Rect();
        const auto committed = !commit.empty() && !*frame.raw && s->custom && current == s->view
                                   ? current : 0;
        s->update(frame);
        if (!commit.empty()) {
            s->numeric = std::isdigit(static_cast<unsigned char>(commit.back()));
            s->history = true;
        }
        auto ref = ic->watch();
        // A synchronous commit can reset or destroy this input context.
        s->view = current = queued = 0;
        const auto token = s->token;
        if (!commit.empty()) {
            logTest("submitted via InputContext");
            auto close =
                key < 128 &&
                        std::string_view("([<{\\\"'").find(char(key)) != std::string_view::npos &&
                        pairField(ic, s) && s->chinese && !s->url
                    ? closing(commit)
                    : string{};
            if (close.empty())
                ic->commitString(commit);
            else {
                ink_pair_closed(s->core, key);
                if (ic->capabilityFlags().test(CapabilityFlag::CommitStringWithCursor)) {
                    ic->commitStringWithCursor(commit + close, utf8::length(commit));
                } else {
                    if (s->pendingClosers.size() < 48)
                        s->pendingClosers.insert(0, close);
                    ic->commitString(commit);
                }
            }
        }
        if (ref.get() && valid(ic) && state(ic)->view == 0 && state(ic)->token == token)
            publish(ic, committed);
        return frame.handled != 0;
    }
    bool choose(InputContext *ic, uint32_t serial, uint32_t i) {
        if (!valid(ic))
            return false;
        auto *s = state(ic);
        if (!serial || s->view != serial || i >= s->rows.size())
            return false;
        if (s->emoji) {
            const auto text = s->rows[i];
            auto closers = std::move(s->pendingClosers);
            s->clear();
            s->pendingClosers = std::move(closers);
            hide();
            auto ref = ic->watch();
            ic->commitString(text);
            if (ref.get() && valid(ic) && !state(ic)->view)
                publish(ic);
            return true;
        }
        if (s->recall.selecting && s->rows[i] == s->recall.word) {
            // Choosing the text already in the document isn't a second vote.
            cancel(ic);
            return true;
        }
        return dispatch(ic, s->recall.selecting ? INK_REPLACE : INK_PICK, false, i);
    }
    void toggle(InputContext *ic) {
        auto *s = state(ic);
        auto ref = ic->watch();
        const bool english = !s->english;
        if (s->recall.selecting || s->prediction || (s->raw.empty() && !s->pendingClosers.empty())) {
            cancel(ic);
            if (!ref.get() || !valid(ic))
                return;
        }
        if (!s->raw.empty()) {
            if (shortcuts.pending == "finish") {
                if (!dispatch(ic, INK_FINISH))
                    return;
            } else {
                auto text = s->raw;
                cancel(ic);
                if (ref.get() && valid(ic) && shortcuts.pending != "cancel")
                    ic->commitString(text);
            }
        }
        if (!ref.get() || !valid(ic))
            return;
        auto *next = state(ic);
        next->english = english;
        if (!privateMode)
            ink_language_changed(runtime.get(), !english);
        ic->updateUserInterface(UserInterfaceComponent::StatusArea);
        next->recall = {};
        next->pathInput = next->tilde = next->numeric = next->history = false;
        ink_clear(next->core);
        if (!privateMode && !applications.remember(next->choice, english, saveModes))
            FCITX_WARN() << "InkFlow cannot persist language choice";
        inst->showCustomInputMethodInformation(ic, english ? "InkFlow · EN" : tr("InkFlow · 中", "InkFlow · 中", "InkFlow · ZH"));
        logTest(english ? "English passthrough" : "Chinese");
    }
    bool manage(InputContext *ic, uint32_t action, uint32_t row) {
        auto *s = state(ic);
        if (s->recall.selecting || row >= s->rows.size() || action < INK_PIN || action > INK_LAST)
            return false;
        uint32_t need = action == INK_REMOVE  ? INK_CAN_REMOVE
                        : action == INK_UNFIX ? INK_FIXED
                        : action >= INK_FIRST ? INK_CAN_EDGE
                                              : INK_CAN_PIN;
        if (!(s->actions[row] & need))
            return false;
        logTest("candidate action " + std::to_string(action));
        return dispatch(ic, action, false, row);
    }
    bool showEmoji(InputContext *ic, State *s) {
        // Query only the selected word on an explicit request. No lookup or
        // ranking cost on normal keystrokes, and no emoji learning as Hanzi.
        auto *provider = inst->addonManager().addon("emoji", true);
        if (!provider) {
            inst->showCustomInputMethodInformation(ic, tr("请安装或启用 Fcitx5 Emoji 模块", "請安裝或啟用 Fcitx5 Emoji 模組", "Install or enable the Fcitx5 Emoji module"));
            return true;
        }
        std::vector<string> matches;
        for (const auto &keyword : {s->rows[s->selected], s->raw}) {
            for (const auto &item : provider->call<IEmoji::query>("zh", keyword, true)) {
                if (matches.size() >= s->count)
                    break;
                if (!item.empty() &&
                    std::find(matches.begin(), matches.end(), item) == matches.end())
                    matches.push_back(item);
            }
            if (!matches.empty())
                break;
        }
        if (matches.empty()) {
            inst->showCustomInputMethodInformation(ic, tr("没有匹配的表情", "沒有符合的表情", "No matching emoji"));
            return true;
        }
        s->emoji = std::make_unique<State::SavedPage>(
            State::SavedPage{std::move(s->rows), s->actions, s->selected});
        s->rows = std::move(matches);
        s->actions.fill(0);
        s->selected = 0;
        s->confirmView = 0;
        publish(ic);
        return true;
    }
    // Keys typed directly into the application never reach ink_live_key.
    // Keep the native event untouched and only send the type of feedback.
    bool passThrough(Key key) {
        auto mods = key.states();
        if (privateMode || mods.test(KeyState::Ctrl) || mods.test(KeyState::Alt) ||
            mods.test(KeyState::Super))
            return false;
        auto k = key.sym();
        bool deletion = k == FcitxKey_BackSpace || k == FcitxKey_Delete || k == FcitxKey_KP_Delete;
        auto ch = Key::keySymToUnicode(k);
        if (k == FcitxKey_Return || k == FcitxKey_KP_Enter)
            ink_text_press(runtime.get(), INK_PRESS_ENTER);
        else if (deletion || (ch >= 32 && ch != 127))
            ink_text_press(runtime.get(), deletion ? INK_PRESS_DELETE : INK_PRESS_TEXT);
        return false;
    }
    bool handle(InputContext *ic, Key key, Key raw) {
        if (!valid(ic) || key.isModifier())
            return false;
        auto *s = state(ic);
        auto mods = key.states();
        auto k = key.sym();
        const bool shift = mods.test(KeyState::Shift);
        const bool composing = !s->raw.empty();
        const auto op =
            s->url && key.isSimple() ? string{} : shortcuts.lookup(key, inst->globalConfig());
        if (s->recall.selecting) {
            if (op == "prev" || op == "next")
                return dispatch(ic, op == "prev" ? INK_PREV : INK_NEXT);
            if (!key.hasModifier()) {
                if (k == FcitxKey_Up || k == FcitxKey_Down)
                    return dispatch(ic, k == FcitxKey_Up ? INK_UP : INK_DOWN);
                if (k == FcitxKey_space || k == FcitxKey_Return || k == FcitxKey_KP_Enter)
                    return choose(ic, s->view, s->selected);
                if (key.isDigit()) {
                    choose(ic, s->view, unsigned(key.digit() - 1));
                    return true;
                }
            }
            cancel(ic);
            if (k == FcitxKey_Escape || k == FcitxKey_BackSpace || op == "reselect")
                return true;
            return passThrough(key);
        }
        if (!composing && op == "reselect" && applications.reselect() && !privateMode &&
            !s->english && s->choice.field == Applications::Field::Text)
            return reopen(ic, s);
        s->recall = {};
        // Idle suggestions are click-only. A digit, arrow or space still goes to the app.
        if (s->prediction) {
            if (!key.isLAZ() || key.hasModifier()) {
                cancel(ic);
                if (k == FcitxKey_Escape)
                    return true;
            }
        }
        if (!composing && raw.states().test(KeyState::CapsLock) &&
            !raw.states().test(KeyState::Shift) && key.sym() >= FcitxKey_A &&
            key.sym() <= FcitxKey_Z)
            return passThrough(key);
        if (s->emoji) {
            if (op == "emoji" || k == FcitxKey_Escape || k == FcitxKey_BackSpace) {
                s->restorePage();
                publish(ic);
                return true;
            }
            if (op == "second" || op == "third") {
                const unsigned i = op == "second" ? 1 : 2;
                if (i < s->rows.size())
                    choose(ic, s->view, i);
                return true;
            }
            if (key.isDigit() && key.digit() > 0) {
                auto i = static_cast<unsigned>(key.digit() - 1);
                if (i < s->rows.size())
                    choose(ic, s->view, i);
                return true;
            }
            if (key.isSimple()) {
                auto n = s->rows.size();
                if (k == FcitxKey_space || k == FcitxKey_Return || k == FcitxKey_KP_Enter)
                    return choose(ic, s->view, s->selected);
                if (k == FcitxKey_Up || k == FcitxKey_Down) {
                    s->selected = (s->selected + (k == FcitxKey_Up ? n - 1 : 1)) % n;
                    publish(ic);
                    return true;
                }
            }
            // Restore the source view before further editing or toggles.
            s->restorePage();
            publish(ic);
            if (!valid(ic))
                return false;
        }
        if (op == "switch") {
            toggle(ic);
            return true;
        }
        if (op == "private") {
            privateMode = !privateMode;
            cancel(ic);
            ink_private(s->core, privateMode);
            ic->updateUserInterface(UserInterfaceComponent::StatusArea);
            inst->showCustomInputMethodInformation(ic, privateMode ? tr("InkFlow · 无痕已开启", "InkFlow · 已開啟無痕模式", "InkFlow · Private mode on")
                                                                   : tr("InkFlow · 无痕已关闭", "InkFlow · 已關閉無痕模式", "InkFlow · Private mode off"));
            return true;
        }
        if (s->english)
            return passThrough(key);
        if (!composing && !s->pendingClosers.empty()) {
            if (k == FcitxKey_Escape) {
                cancel(ic);
                return true;
            }
            if (k == FcitxKey_Tab || k == FcitxKey_Right)
                return stepOver(ic, s,
                                k == FcitxKey_Tab ? uint32_t(FcitxKey_Tab) : uint32_t(INK_RIGHT));
        }
        if (op == "punct") {
            if (dispatch(ic, INK_PUNCT) && !composing)
                inst->showCustomInputMethodInformation(ic, s->chinese ? tr("中文标点", "中文標點", "Chinese punctuation") : tr("英文标点", "英文標點", "English punctuation"));
            return true;
        }
        if (op == "width" || op == "traditional") {
            auto *action =
                inst->userInterfaceManager().lookupAction(op == "width" ? "fullwidth" : "chttrans");
            if (!action)
                return false;
            action->activate(ic);
            return true;
        }
        if (!composing && !s->pathInput) {
            if (op == "quick")
                return dispatch(ic, INK_QUICK);
            if (op == "unicode")
                return dispatch(ic, INK_UNICODE);
            if (op == "calc")
                return dispatch(ic, INK_EXPRESSION);
            if (op == "date")
                return dispatch(ic, INK_DATE);
            if (op == "symbol")
                return dispatch(ic, INK_SYMBOL);
            if (op == "chaizi")
                return dispatch(ic, INK_CHAIZI);
        }
        if (composing && !s->tool && !s->url && op == "emoji" && !s->rows.empty())
            return showEmoji(ic, s);
        if (composing) {
            if (!s->tool && !s->url && !s->prediction) {
                if (op == "expand" && !s->rows.empty())
                    return dispatch(ic, INK_EXPAND);
                if (op == "reading" && !s->rows.empty())
                    return dispatch(ic, INK_READING);
                if (op == "erase_syllable")
                    return dispatch(ic, INK_ERASE_SYLLABLE);
                if (op == "syllable_left")
                    return dispatch(ic, INK_SYLLABLE_LEFT);
                if (op == "syllable_right")
                    return dispatch(ic, INK_SYLLABLE_RIGHT);
            }
            if (op == "theme" && workerReady && s->choice.theme.empty())
                return writeWorker("N");
            if (op == "edit")
                return dispatch(ic, INK_EDIT_LEFT);
            if (op == "edit_right")
                return dispatch(ic, INK_EDIT_RIGHT);
            if (!s->rows.empty()) {
                if (op == "second" || op == "third") {
                    auto row = op == "second" ? 1u : 2u;
                    if (row < s->rows.size())
                        return dispatch(ic, INK_PICK, false, row);
                    return true;
                }
                if (op == "fix" && s->selected >= 5)
                    return true;
                // Arithmetic '-' is an operand separator, not page navigation.
                if (s->tool == INK_EXPRESSION && k == FcitxKey_minus && key.isSimple())
                    return dispatch(ic, '-');
                if (op == "prev" || op == "next")
                    return dispatch(ic, op == "prev" ? INK_PREV : INK_NEXT);
                if (op == "remove") {
                    auto currentTime = now(CLOCK_MONOTONIC);
                    if (!(s->actions[s->selected] & INK_CAN_REMOVE))
                        return true;
                    if (s->confirmView != s->view || currentTime > s->confirmUntil) {
                        s->confirmView = s->view;
                        s->confirmUntil = currentTime + 2500000;
                        auto &panel = ic->inputPanel();
                        panel.setAuxUp(Text(tr("再次按删除快捷键移除该词", "再按一次刪除快捷鍵以移除此詞", "Press the remove shortcut again to confirm")));
                        ic->updateUserInterface(UserInterfaceComponent::InputPanel);
                        return true;
                    }
                    s->confirmView = 0;
                    return manage(ic, INK_REMOVE, s->selected);
                }
                if (op == "pin" || op == "fix" || op == "unfix" || op == "first" || op == "last") {
                    auto action = op == "pin"     ? uint32_t(INK_PIN)
                                  : op == "fix"   ? INK_FIX_1 + s->selected
                                  : op == "unfix" ? uint32_t(INK_UNFIX)
                                  : op == "first" ? uint32_t(INK_FIRST)
                                                  : uint32_t(INK_LAST);
                    manage(ic, action, s->selected);
                    return true;
                }
            }
        }
        // A native paste or replacement selection must not leave stale
        // preedit anchored to the old cursor in Qt, GTK and browser clients.
        if (composing && key.check(Key(FcitxKey_Insert, KeyState::Shift))) {
            cancel(ic);
            return false;
        }
        if (mods.test(KeyState::Ctrl) || mods.test(KeyState::Alt) || mods.test(KeyState::Super)) {
            s->pathInput = s->tilde = false;
            // Leave clipboard and application undo operations to the editor,
            // without later inserting an obsolete composition into its new selection.
            const auto letter = Key::keySymToUnicode(k);
            if (composing && mods.test(KeyState::Ctrl) && !mods.test(KeyState::Alt) &&
                letter < 128 && std::string_view("vVxXaAzZyY").find(char(letter)) != string::npos)
                cancel(ic);
            return false;
        }
        if (!bound)
            bind();
        // Fcitx handles keypad digits with NumLock as well as the number row.
        uint32_t code = key.isDigit() ? '0' + key.digit() : Key::keySymToUnicode(k);
        switch (k) {
        case FcitxKey_Left:
            code = INK_LEFT;
            break;
        case FcitxKey_Right:
            code = INK_RIGHT;
            break;
        case FcitxKey_Delete:
            code = INK_DELETE;
            break;
        case FcitxKey_BackSpace:
            code = INK_BACK;
            break;
        case FcitxKey_Return:
        case FcitxKey_KP_Enter:
            code = INK_ENTER;
            break;
        case FcitxKey_Home:
            code = INK_HOME;
            break;
        case FcitxKey_End:
            code = INK_END;
            break;
        case FcitxKey_Escape:
            code = INK_ESC;
            break;
        case FcitxKey_Up:
            code = INK_UP;
            break;
        case FcitxKey_Down:
            code = INK_DOWN;
            break;
        default:
            if (code < 32 || code > 126)
                return passThrough(key);
        }
        if (!composing) {
            // Respect explicit Unix path prefixes. Once inside a path, allow
            // punctuation, upper/lowercase, digits and backspace unchanged.
            if (applications.paths()) {
                if (s->pathInput && (code == INK_BACK || (code > 32 && code < 127)))
                    return passThrough(key);
                s->pathInput = code == '/' && (s->tilde || !s->numeric);
                s->tilde = code == '~';
                if (s->pathInput || s->tilde) {
                    s->numeric = false;
                    return passThrough(key);
                }
            }
            if ((code == ')' || code == ']' || code == '>' || code == '"' || code == 39 ||
                 code == '}') &&
                stepOver(ic, s, code)) {
                if (!privateMode)
                    ink_text_press(runtime.get(), INK_PRESS_TEXT);
                return true;
            }
            const bool digit = code >= '0' && code <= '9';
            const bool delimiter =
                s->numeric && applications.numbers() && code < 128 &&
                std::string_view(".-:/%").find(static_cast<char>(code)) != std::string_view::npos;
            s->numeric = digit;
            if (digit || delimiter || code >= 256 || code == 32)
                return passThrough(key);
        }
        if (!composing && code >= 'A' && code <= 'Z')
            return passThrough(key);
        return dispatch(ic, code, shift);
    }

  public:
    explicit Engine(Instance *i) : inst(i) {
        inst->inputContextManager().registerProperty("inkflowState", &props);
        auto timer = [this](auto fn) {
            auto t = inst->eventLoop().addTimeEvent(CLOCK_MONOTONIC, now(CLOCK_MONOTONIC) + 1000000,
                                                    1000, [fn](EventSourceTime *, uint64_t) {
                                                        fn();
                                                        return true;
                                                    });
            t->setEnabled(false);
            return t;
        };
        deadline = timer([this] {
            if (rendering)
                recover();
            else
                fallback();
        });
        reap = timer([this] {
            std::erase_if(exiting, [](pid_t child) {
                const auto result = waitpid(child, nullptr, WNOHANG);
                return result == child || (result < 0 && errno == ECHILD);
            });
            if (!exiting.empty())
                arm(reap.get(), 250000);
        });
        idle = timer([this] { rest(); });
        resume = timer([this] { resumePanel(); });
        rebind = timer([this] {
            auto *ic = active.get();
            if (valid(ic) && state(ic)->waiting)
                bind();
        });
        handover = timer([this] { swapReady(); });
        startup = timer([this] { recover(); });
        retry = timer([this] {
            dropWorker();
            recovering = false;
            if (!shell.empty()) {
                ++health.retries;
                start();
            }
        });
        watches.push_back(inst->watchEvent(
            EventType::InputContextKeyEvent, EventWatcherPhase::PreInputMethod, [this](Event &ev) {
                auto &key = static_cast<KeyEvent &>(ev);
                if (!key.isRelease() && key.inputContext() == active.get())
                    state(key.inputContext())->tap = FcitxKey_None;
            }));
        applications.reload();
        renderer = applications.renderer();
        auto *dbusAddon = inst->addonManager().addon("dbus", true);
        if (!dbusAddon)
            return;
        bus = dbusAddon->call<IDBusModule::bus>();
        if (!bus)
            return;
        object = bus->addObject(control, [this](dbus::Message &m) {
            if (m.interface() == "org.inkflow.Diagnostics" && m.signature().empty()) {
                if (m.member() == "ReloadDisplay") {
                    auto *ic = active.get();
                    if (!ic || (state(ic)->raw.empty() && !state(ic)->prediction)) {
                        applications.reload();
                        syncRenderer();
                    }
                    m.createReply().send();
                    return true;
                }
                auto reply = m.createReply();
                if (m.member() == "Status") {
                    auto *ic = active.get();
                    reply << health.status(getpid(), pid, workerReady, bound, recovering,
                                           valid(ic) && ink_personal_active(state(ic)->core),
                                           privateMode, renderer, backend);
                } else if (m.member() == "RestartPanel") {
                    auto stamp = now(CLOCK_MONOTONIC);
                    bool ok = renderer != "native" && !recovering && !shell.empty() &&
                              stamp - lastRestart > 2000000;
                    if (ok) {
                        lastRestart = stamp;
                        recover(true);
                    }
                    reply << ok;
                } else
                    return false;
                reply.send();
                return true;
            }
            if (m.interface() != iface || shell.empty() || m.sender() != shell)
                return false;
            if (m.member() == "Pick" && m.signature() == "uddu") {
                uint32_t id, row;
                double x, y;
                m >> id >> x >> y >> row;
                if (id == current && id && valid(active.get()) && state(active.get())->view == id &&
                    row < 9 && x >= 0 && x < 1152 && y >= 0 && y < 384) {
                    logTest("pointer request");
                    writeWorker("C\t" + std::to_string(id) + "\t" + std::to_string(x) + "\t" +
                                std::to_string(y) + "\t" + std::to_string(row));
                }
            } else if (m.member() == "Turn" && m.signature() == "uu") {
                uint32_t id, direction;
                m >> id >> direction;
                auto *ic = active.get();
                if (id && id == current && valid(ic) && state(ic)->view == id && state(ic)->custom &&
                    (direction == 1 || direction == 2) && (state(ic)->paging() & direction))
                    dispatch(ic, direction == 1 ? INK_PREV : INK_NEXT);
            } else if (m.member() == "Manage" && m.signature() == "uuu") {
                uint32_t id, row, op;
                m >> id >> row >> op;
                auto *ic = active.get();
                if (id && id == current && valid(ic) && state(ic)->view == id && state(ic)->custom)
                    manage(ic, op, row);
            } else if (m.member() == "Disconnected") {
                fallback();
                bound = false;
                lastBind = 0;
            } else if (m.member() == "Available") {
                bound = false;
                lastBind = 0;
                start();
                bind();
            } else
                return false;
            m.createReply().send();
            return true;
        });
        watcher = std::make_unique<dbus::ServiceWatcher>(*bus);
        watchShell = watcher->watchService(
            "org.gnome.Shell", [this](const string &, const string &, const string &owner) {
                if (bound)
                    fallback();
                shell = owner;
                bound = false;
                bindingNow = false;
                binding.reset();
                lastBind = 0;
                if (!shell.empty()) {
                    start();
                    bind();
                }
            });
        for (auto type :
             {EventType::InputContextCursorRectChanged, EventType::InputContextCapabilityChanged,
              EventType::InputContextSurroundingTextUpdated,
              EventType::InputContextFocusOut, EventType::InputContextDestroyed}) {
            watches.push_back(
                inst->watchEvent(type, EventWatcherPhase::Default, [this, type](Event &e) {
                    auto *ic = static_cast<InputContextEvent &>(e).inputContext();
                    if (ic != active.get())
                        return;
                    if (type == EventType::InputContextFocusOut ||
                        type == EventType::InputContextDestroyed) {
                        if (type == EventType::InputContextFocusOut) {
                            state(ic)->clear();
                            state(ic)->retireLater(inst);
                            ic->inputPanel().reset();
                        }
                        hide();
                        active.unwatch();
                        return;
                    }
                    if (type == EventType::InputContextSurroundingTextUpdated) {
                        // Pointer and accessibility edits may move the cursor
                        // without a key event or focus change. Invalidate a
                        // reopened list before another click reaches the core.
                        auto *s = state(ic);
                        if (s->recall.selecting && !matchesCommit(ic, s))
                            cancel(ic);
                        return;
                    }
                    if (type == EventType::InputContextCapabilityChanged) {
                        applyMode(ic, false);
                        if (valid(ic) && state(ic)->waiting && canDraw(ic))
                            arm(resume.get(), 1);
                        return;
                    }
                    if (secret(ic)) {
                        cancel(ic);
                        return;
                    }
                    if (state(ic)->waiting && canDraw(ic))
                        arm(resume.get(), 1);
                    if (type == EventType::InputContextCursorRectChanged && state(ic)->custom &&
                        valid(ic)) {
                        if (!canDraw(ic)) {
                            fallback();
                            return;
                        }
                        auto m = bus->createMethodCall(shell.c_str(), path, iface, "Move");
                        m << state(ic)->view;
                        anchor(m, ic);
                        m.send();
                    }
                }));
        }
    }
    ~Engine() override {
        // Fcitx may have stopped its event loop before unloading add-ons.
        // Do not arm timers or issue asynchronous D-Bus requests here. Shell
        // releases the surface when the Fcitx bus owner disappears.
        socket.give(-1);
        auto stop = [](pid_t child) {
            if (child <= 0 || waitpid(child, nullptr, WNOHANG) != 0)
                return;
            kill(child, SIGKILL);
            while (waitpid(child, nullptr, 0) < 0 && errno == EINTR) {
            }
        };
        if (pending)
            stop(pending->pid);
        stop(pid);
        for (const auto child : exiting)
            stop(child);
        ink_finish_preparation(runtime.get());
        ink_shutdown();
    }
    string subModeLabelImpl(const InputMethodEntry &, InputContext &ic) override {
        if (secret(&ic))
            return "IF";
        return state(&ic)->english ? "EN" : (privateMode ? tr("隐", "隱", "P") : tr("中", "中", "ZH"));
    }
    string subMode(const InputMethodEntry &, InputContext &ic) override {
        if (secret(&ic))
            return {};
        return string(state(&ic)->english ? tr("英文", "英文", "English") : tr("中文", "中文", "Chinese")) + (privateMode ? tr(" · 无痕", " · 無痕", " · Private") : "");
    }
    void invokeActionImpl(const InputMethodEntry &entry, InvokeActionEvent &e) override {
        auto *ic = e.inputContext();
        if (!valid(ic) || e.action() != InvokeActionEvent::Action::LeftClick || e.cursor() < 0) {
            InputMethodEngineV3::invokeActionImpl(entry, e);
            return;
        }
        auto *s = state(ic);
        if (s->raw.empty() || s->recall.selecting || s->emoji || s->tool || s->url || s->focusEnd != s->caret)
            return;
        // Only translate an unambiguous ASCII preedit prefix. A separator
        // inserted by MSIME occupies a display column but no typed byte.
        size_t raw = 0;
        if (size_t(e.cursor()) > s->shown.size())
            return;
        for (int i = 0; i < e.cursor(); ++i) {
            const char c = s->shown[i];
            if (raw < s->raw.size() && c == s->raw[raw])
                ++raw;
            else if (c != 39 && c != ' ')
                return;
        }
        if (dispatch(ic, INK_CARET, false, raw))
            e.filter();
    }
    void activate(const InputMethodEntry &, InputContextEvent &e) override {
        auto *ic = e.inputContext();
        if (active.get() != ic)
            hide();
        active = ic->watch();
        state(ic)->keep();
        applyMode(ic, true);
        if (valid(ic) && !state(ic)->english)
            ink_prepare(runtime.get(), !privateMode);
        start();
        bind();
        for (const auto *name : {"chttrans", "fullwidth"}) {
            inst->addonManager().addon(name, true);
            if (auto *action = inst->userInterfaceManager().lookupAction(name))
                ic->statusArea().addAction(StatusGroup::InputMethod, action);
        }
        logTest("activated " + string(ic->frontendName()));
    }
    void deactivate(const InputMethodEntry &, InputContextEvent &e) override {
        auto *ic = e.inputContext();
        auto ref = ic->watch();
        cancel(ic);
        if (ref.get())
            state(ic)->retireLater(inst);
        if (active.get() == ic)
            active.unwatch();
    }
    void reset(const InputMethodEntry &, InputContextEvent &e) override {
        cancel(e.inputContext());
    }
    void keyEvent(const InputMethodEntry &, KeyEvent &e) override {
        auto *ic = e.inputContext();
        // Some frontends deliver the first key before the old context's
        // focus-out. Switch to the focused IC without transferring preedit.
        if (active.get() != ic && ic->hasFocus() && inst->inputMethod(ic) == "inkflow") {
            if (auto *old = active.get()) {
                hide();
                state(old)->clear();
                state(old)->retireLater(inst);
                old->inputPanel().reset();
            }
            active = ic->watch();
            state(ic)->keep();
            applyMode(ic, true);
        }
        if (!valid(ic))
            return;
        auto *s = state(ic);
        auto key = e.key();
        if (e.isRelease()) {
            if (s->tap != FcitxKey_None && s->tap == key.sym()) {
                s->tap = FcitxKey_None;
                if (inst->globalConfig().checkModifierOnlyKeyTimeout(s->tapTime)) {
                    toggle(ic);
                    e.filterAndAccept();
                }
            }
            return;
        }
        if (s->raw.empty() || s->recall.selecting) {
            applications.reload();
            if (s->choice.generation != applications.generation)
                applyMode(ic, false);
        }
        shortcuts.reload(base);
        s->tap = FcitxKey_None;
        if (key.isModifier()) {
            if (shortcuts.lookup(key, inst->globalConfig()) == "switch") {
                s->tap = key.sym();
                s->tapTime = now(CLOCK_MONOTONIC);
            }
            return;
        }
        keyTime = now(CLOCK_MONOTONIC);
        auto ref = ic->watch();
        bool handled = handle(ic, e.key(), e.rawKey());
        keyTime = 0;
        if (handled) {
            e.filterAndAccept();
        } else if (ref.get() && valid(ic) && state(ic)->raw.empty()) {
            auto *after = state(ic);
            if (!after->pendingClosers.empty()) {
                cancel(ic);
                return;
            }
            if (after->history) {
                ink_clear(after->core);
                after->history = false;
            }
            if (key.hasModifier() || Key::keySymToUnicode(key.sym()) == 0)
                after->numeric = false;
        }
    }
};
class Factory : public AddonFactory {
  public:
    AddonInstance *create(AddonManager *m) override { return new Engine(m->instance()); }
};
} // namespace
FCITX_ADDON_FACTORY_V2(inkflow, Factory);
