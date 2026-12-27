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
#include <fcitx-utils/dbus/servicewatcher.h>
#include <fcitx-utils/dbus/bus.h>
#include <fcitx-utils/event.h>
#include <fcitx-utils/unixfd.h>
#include <fcitx-module/dbus/dbus_public.h>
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
#include "engine.h"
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
    msime_engine_session *s = nullptr;
    uint64_t rev = 0;
    uint32_t view = 0, total = 0, offset = 0, selected = 0;
    string raw, shown, symbols;
    uint32_t flags = 0, caret = 0;
    std::vector<string> rows;
    bool custom = false, standard = false;
    ~State() override {
        if (s)
            msime_engine_session_free(s);
    }
    Options opt{};
    bool open(const EnginePaths &paths, const string &base) {
        if (s && !raw.empty())
            return true;
        const auto next = Options::load(base + "/input.conf");
        if (s && opt == next)
            return true;
        if (s)
            msime_engine_session_free(s);
        s = nullptr;
        opt = next;
        view = selected = offset = 0;
        auto cfg = paths.config(opt);
        if (cfg.empty() || msime_engine_session_new(cfg.data(), cfg.size(), &s) != 0) {
            FCITX_ERROR() << "InkFlow failed to create session: " << msime_engine_last_error();
            return false;
        }
        msime_engine_set_int(s, MSIME_ENGINE_OPTION_FIRST_PAGE_ROWS, opt.count);
        return true;
    }
    bool snapshot() {
        auto v = init<msime_engine_state>();
        if (msime_engine_state_get(s, &v) != 0)
            return false;
        rev = v.revision;
        raw = copy(v.editing_text);
        shown = copy(v.preedit);
        symbols = copy(v.spelling_symbols);
        flags = v.flags;
        caret = v.caret_byte;
        total = v.candidate_count;
        if (offset >= total)
            offset = 0;
        rows.clear();
        for (uint32_t i = offset; i < total && i < offset + opt.count; i++) {
            auto c = init<msime_engine_candidate>();
            if (msime_engine_candidate_get(s, rev, i, &c) != 0)
                return false;
            rows.push_back(copy(c.word));
        }
        if (selected >= rows.size())
            selected = 0;
        return true;
    }
    void clear() {
        if (s) {
            auto r = init<msime_engine_result>();
            msime_engine_command(s, MSIME_ENGINE_COMMAND_CANCEL, &r);
            msime_engine_reset_context(s);
            if (!snapshot() || !raw.empty()) {
                msime_engine_session_free(s);
                s = nullptr;
            }
        }
        rows.clear();
        raw.clear();
        shown.clear();
        symbols.clear();
        total = flags = offset = selected = view = 0;
        custom = standard = false;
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
bool secret(InputContext *ic) {
    auto f = ic->capabilityFlags();
    return f.test(CapabilityFlag::Password) || f.test(CapabilityFlag::Sensitive) ||
           f.test(CapabilityFlag::Disable);
}
class Engine final : public InputMethodEngine {
    Instance *inst;
    string base = basePath();
    EnginePaths paths{base, base};
    SimpleInputContextPropertyFactory<State> props;
    TrackableObjectReference<InputContext> active;
    std::vector<std::unique_ptr<HandlerTableEntry<EventHandler>>> watches;
    dbus::Bus *bus = nullptr;
    std::unique_ptr<dbus::ServiceWatcher> watcher;
    std::unique_ptr<dbus::ServiceWatcherEntry> watchShell;
    std::unique_ptr<dbus::Slot> object, binding, frame;
    string shell;
    uint32_t counter = 0, rendering = 0, uploading = 0, current = 0, queued = 0, lastRequested = 0;
    bool workerReady = false, bound = false, bindingNow = false;
    uint64_t lastBind = 0, testKeyTime = 0;
    pid_t pid = -1;
    UnixFD socket, pool;
    std::unique_ptr<EventSourceIO> io;
    std::unique_ptr<EventSourceTime> deadline;
    State *state(InputContext *ic) { return ic->propertyFor(&props); }
    bool valid(InputContext *ic) {
        return ic && active.get() == ic && ic->hasFocus() && !secret(ic) &&
               inst->inputMethod(ic) == "inkflow";
    }
    bool canDraw(InputContext *ic) {
        return bound && workerReady && valid(ic) && ic->cursorRect().height() > 0 &&
               ic->capabilityFlags().test(CapabilityFlag::Preedit);
    }
    bool writeWorker(const string &str) {
        return socket.fd() >= 0 && send(socket.fd(), str.data(), str.size(),
                                        MSG_NOSIGNAL | MSG_DONTWAIT) == (ssize_t)str.size();
    }
    void hide() {
        queued = current = lastRequested = 0;
        if (deadline)
            deadline->setEnabled(false);
        if (bound && !shell.empty()) {
            auto m = bus->createMethodCall(shell.c_str(), path, iface, "Hide");
            m.send();
        }
        if (workerReady)
            writeWorker("H");
    }
    // GNOME's native text-input path can lack a classic popup entirely.
    // Keep choices visible as non-committing preedit on that route only.
    void inlineChoices(InputContext *ic, State *s) {
        if (shell.empty() || string(ic->frontendName()) != "ibus" ||
            !ic->capabilityFlags().test(CapabilityFlag::Preedit) || s->rows.empty())
            return;
        auto &p = ic->inputPanel();
        Text t = p.clientPreedit();
        auto pos = t.cursor();
        for (size_t i = 0; i < s->rows.size(); i++) {
            auto txt = std::to_string(i + 1) + " " + s->rows[i];
            t.append(i == s->selected ? "  【" + txt + "】" : "  " + txt, TextFormatFlag::DontCommit);
        }
        t.setCursor(pos);
        p.setClientPreedit(t);
        p.setCandidateList(nullptr);
    }
    void fallback() {
        auto *ic = active.get();
        hide();
        if (!valid(ic))
            return;
        auto *s = state(ic);
        if (!s->custom)
            return;
        s->standard = true;
        s->custom = false;
        ic->inputPanel().setCustomInputPanelCallback(nullptr);
        inlineChoices(ic, s);
        auto ref = ic->watch();
        ic->updatePreedit();
        if (!ref.get() || !valid(ic))
            return;
        ic->updateUserInterface(UserInterfaceComponent::InputPanel);
        logTest("standard fallback");
    }
    void dropWorker() {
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
        if (pid > 0) {
            // Fcitx reaps exited children. Never wait for a GPU driver on the UI thread.
            if (waitpid(pid, nullptr, WNOHANG) == 0)
                kill(pid, SIGKILL);
            pid = -1;
        }
    }
    void start() {
        if (pid > 0 || !bus || shell.empty())
            return;
        int fd = memfd_create("inkflow", MFD_CLOEXEC | MFD_ALLOW_SEALING);
        if (fd < 0)
            return;
        pool = UnixFD::own(fd);
        if (ftruncate(fd, slotsize * 3) < 0 || fcntl(fd, F_ADD_SEALS, F_SEAL_SHRINK | F_SEAL_GROW) < 0)
            return;
        int fds[2];
        if (socketpair(AF_UNIX, SOCK_SEQPACKET | SOCK_CLOEXEC, 0, fds) < 0)
            return;
        socket = UnixFD::own(fds[0]);
        UnixFD child = UnixFD::own(fds[1]);
        UnixFD ipc(child.fd(), 10), buf(fd, 10);
        posix_spawn_file_actions_t actions;
        posix_spawn_file_actions_init(&actions);
        posix_spawn_file_actions_adddup2(&actions, ipc.fd(), 3);
        posix_spawn_file_actions_adddup2(&actions, buf.fd(), 4);
        posix_spawn_file_actions_addclosefrom_np(&actions, 5);
        string exe = base + "/lib/inkflow-panel";
        char *argv[] = {exe.data(), const_cast<char *>("--fcitx-child"), nullptr};
        int result = posix_spawn(&pid, exe.c_str(), &actions, nullptr, argv, environ);
        posix_spawn_file_actions_destroy(&actions);
        if (result) {
            pid = -1;
            return;
        }
        logTest("worker spawned");
        io = inst->eventLoop().addIOEvent(
            socket.fd(), IOEventFlags{IOEventFlag::In, IOEventFlag::Hup, IOEventFlag::Err},
            [this](EventSourceIO *event, int fd, IOEventFlags) {
                char data[32768];
                ssize_t n = recv(fd, data, sizeof data, MSG_DONTWAIT);
                if (n <= 0) {
                    if (n < 0 && (errno == EINTR || errno == EAGAIN))
                        return true;
                    event->setEnabled(false);
                    fallback();
                    bound = workerReady = bindingNow = false;
                    rendering = uploading = 0;
                    binding.reset();
                    frame.reset();
                    lastBind = 0;
                    if (pid > 0) {
                        waitpid(pid, nullptr, WNOHANG);
                        pid = -1;
                    }
                    return true;
                }
                receive(string(data, n));
                return true;
            });
    }
    void bind() {
        if (!workerReady || shell.empty() || bound || bindingNow)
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
            return true;
        });
        if (!binding)
            bindingNow = false;
    }
    void anchor(dbus::Message &m, InputContext *ic) {
        auto r = ic->cursorRect();
        m << int32_t(r.left()) << int32_t(r.top()) << int32_t(r.width()) << int32_t(r.height())
          << double(ic->scaleFactor()) << bool(ic->capabilityFlags().test(CapabilityFlag::RelativeRect))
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
        queued = lastRequested = s->view;
        current = 0;
        deadline->setNextInterval(220000);
        deadline->setOneShot();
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
        if (s->raw.size() > 2000 || s->raw.find_first_of("\t\r\n") != string::npos) {
            rendering = 0;
            fallback();
            return;
        }
        string cmd = "P\t" + std::to_string(rendering) + "\t" + std::to_string(rendering % 3) + "\t" +
                     std::to_string(s->selected) + "\t" + std::to_string(s->offset / s->opt.count + 1) +
                     "\t" + s->raw;
        for (const auto &w : s->rows) {
            if (w.find_first_of("\t\r\n") != string::npos || w.size() > 2000) {
                rendering = 0;
                fallback();
                return;
            }
            cmd += "\t" + w;
        }
        if (!writeWorker(cmd)) {
            rendering = 0;
            fallback();
        }
    }
    void receive(const string &data) {
        if (data == "READY") {
            if (fcntl(pool.fd(), F_ADD_SEALS, F_SEAL_FUTURE_WRITE | F_SEAL_SEAL) < 0)
                return;
            workerReady = true;
            logTest("renderer ready");
            bind();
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
        if (rendering != seq)
            return;
        rendering = 0;
        if (!valid(ic) || !bound || !state(ic)->custom || state(ic)->view != seq) {
            pump();
            return;
        }
        uint32_t slot, w;
        string boxes;
        if (type != 'R' || !(in >> slot >> w) || slot != seq % 3 || w == 0 || w > 1152 ||
            !std::getline(in, boxes)) {
            fallback();
            return;
        }
        auto m = bus->createMethodCall(shell.c_str(), path, iface, "Present");
        m << seq << slot << w << boxes;
        anchor(m, ic);
        uploading = seq;
        frame = m.callAsync(400000, [this, seq](dbus::Message &reply) {
            uploading = 0;
            if (reply.isError() || reply.sender() != shell) {
                logTest("frame failure " + reply.errorName());
                fallback();
                bound = false;
                return true;
            }
            auto *target = active.get();
            if (valid(target) && seq == state(target)->view && state(target)->custom) {
                current = seq;
                deadline->setEnabled(false);
                if (trace && testKeyTime) {
                    logTest("frame accepted " + std::to_string(seq) + " microseconds " +
                            std::to_string(now(CLOCK_MONOTONIC) - testKeyTime));
                    testKeyTime = 0;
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
    void publish(InputContext *ic) {
        if (!valid(ic))
            return;
        State *s = state(ic);
        if (!s->snapshot()) {
            cancel(ic);
            return;
        }
        if (++counter == 0)
            ++counter;
        s->view = counter;
        auto &p = ic->inputPanel();
        p.reset();
        bool atEnd = s->caret == s->raw.size();
        auto text = atEnd ? s->shown : s->raw;
        Text t(text, TextFormatFlags{TextFormatFlag::Underline, TextFormatFlag::DontCommit});
        t.setCursor(atEnd ? text.size() : std::min<size_t>(s->caret, text.size()));
        if (ic->capabilityFlags().test(CapabilityFlag::Preedit))
            p.setClientPreedit(t);
        else
            p.setPreedit(t);
        if (!s->rows.empty()) {
            auto list = std::make_unique<CommonCandidateList>();
            list->setSelectionKey(
                {Key(FcitxKey_1), Key(FcitxKey_2), Key(FcitxKey_3), Key(FcitxKey_4), Key(FcitxKey_5)});
            list->setPageSize(s->opt.count);
            for (uint32_t i = 0; i < s->rows.size(); ++i) {
                list->append<Entry>(
                    s->rows[i], [this, v = s->view, i](InputContext *target) { choose(target, v, i); });
            }
            list->setGlobalCursorIndex(s->selected);
            p.setCandidateList(std::move(list));
            if (!s->standard && canDraw(ic)) {
                s->custom = true;
                p.setCustomInputPanelCallback([this](InputContext *target) { request(target); });
            } else {
                if (s->custom)
                    hide();
                s->standard = true;
                s->custom = false;
                inlineChoices(ic, s);
            }
        } else {
            hide();
            s->custom = false;
            s->standard = false;
        }
        if (trace)
            logTest("page=" + std::to_string(s->view) + " rows=" + std::to_string(s->rows.size()) +
                    " custom=" + std::to_string(s->custom) + " frontend=" + string(ic->frontendName()) +
                    " caretHeight=" + std::to_string(ic->cursorRect().height()));
        auto ref = ic->watch();
        ic->updatePreedit();
        if (ref.get() && valid(ic))
            ic->updateUserInterface(UserInterfaceComponent::InputPanel);
    }
    bool finish(InputContext *ic, int rc, msime_engine_result r) {
        if (!valid(ic))
            return false;
        State *s = state(ic);
        if (rc == MSIME_ENGINE_STALE) {
            publish(ic);
            return true;
        }
        if (rc != MSIME_ENGINE_OK) {
            cancel(ic);
            return false;
        }
        std::string commit = r.has_commit ? copy(r.commit) : string();
        auto ref = ic->watch();
        auto old = s->view;
        s->offset = s->selected = 0;
        if (!commit.empty()) {
            logTest("submitted via InputContext");
            ic->commitString(commit);
        }
        if (ref.get() && valid(ic) && state(ic)->view == old)
            publish(ic);
        return r.handled;
    }
    bool choose(InputContext *ic, uint32_t serial, uint32_t i) {
        if (!valid(ic))
            return false;
        auto *s = state(ic);
        if (!serial || s->view != serial || i >= s->rows.size())
            return false;
        s->view = 0;
        current = queued = 0;
        auto r = init<msime_engine_result>();
        int rc = msime_engine_select(s->s, s->rev, s->offset + i, &r);
        return finish(ic, rc, r);
    }
    bool handle(InputContext *ic, Key key) {
        if (!valid(ic) || key.isModifier())
            return false;
        auto mods = key.states();
        if (mods.test(KeyState::Ctrl) || mods.test(KeyState::Alt) || mods.test(KeyState::Super))
            return false;
        auto *s = state(ic);
        auto k = key.sym();
        auto ch = Key::keySymToUnicode(k);
        bool composing = !s->raw.empty();
        if (!s->open(paths, base))
            return false;
        if (s->view == 0 && !s->snapshot())
            return false;
        if (!bound)
            bind();
        if (composing && !s->rows.empty()) {
            if (k == FcitxKey_F6 && workerReady && !mods.test(KeyState::Shift))
                return writeWorker("N");
            if (k == FcitxKey_Down || k == FcitxKey_Up) {
                s->selected =
                    (s->selected + (k == FcitxKey_Down ? 1 : s->rows.size() - 1)) % s->rows.size();
                publish(ic);
                return true;
            }
            bool next = k == FcitxKey_Page_Down || k == FcitxKey_equal;
            if (next || k == FcitxKey_Page_Up || k == FcitxKey_minus) {
                if (next && s->offset == 0) {
                    uint32_t grew = 0;
                    msime_engine_expand_candidates(s->s, &grew);
                    s->snapshot();
                }
                if (next && s->offset + s->opt.count < s->total)
                    s->offset += s->opt.count;
                else if (!next && s->offset >= s->opt.count)
                    s->offset -= s->opt.count;
                s->selected = 0;
                publish(ic);
                return true;
            }
        }
        bool spell = ch > 0 && ch < 128 &&
                     (s->symbols.find((char)ch) != string::npos ||
                      (ch == 39 && (s->flags & MSIME_ENGINE_STATE_TAKES_SEPARATOR)));
        auto r = init<msime_engine_result>();
        int rc;
        if (composing && k == FcitxKey_space && !spell && !s->rows.empty())
            return choose(ic, s->view, s->selected);
        if (ch >= '0' && ch <= '9' && composing && !spell) {
            rc = msime_engine_key_char(s->s, ch, 0, &r);
            if (!rc && !r.handled && !r.has_commit && ch >= '1' && ch <= '5' &&
                ch - '1' < s->rows.size() && !(s->flags & MSIME_ENGINE_STATE_PREDICTION)) {
                s->rev = r.revision;
                return choose(ic, s->view, ch - '1');
            }
        } else if ((ch >= 'a' && ch <= 'z') || (ch >= 'A' && ch <= 'Z') || spell) {
            rc = msime_engine_key_char(
                s->s, ch, mods.test(KeyState::Shift) ? MSIME_ENGINE_KEY_SHIFT_ONLY : 0, &r);
        } else if (ch > 32 && ch < 127 && !(ch >= '0' && ch <= '9')) {
            if (composing && !s->rows.empty() && (s->selected || s->offset)) {
                auto first = init<msime_engine_result>();
                int ret = msime_engine_finish(s->s, s->rev, s->offset + s->selected, &first);
                if (ret != MSIME_ENGINE_OK)
                    return finish(ic, ret, first);
                string joined = first.has_commit ? copy(first.commit) : string();
                rc = msime_engine_key_punct(s->s, ch, &r);
                if (r.has_commit)
                    joined += copy(r.commit);
                r.commit = borrow(joined);
                r.has_commit = !joined.empty();
                return finish(ic, rc, r);
            }
            rc = msime_engine_key_punct(s->s, ch, &r);
        } else {
            if (!composing)
                return false;
            uint32_t command;
            switch (k) {
            case FcitxKey_Return:
            case FcitxKey_KP_Enter:
            case FcitxKey_space:
                command = MSIME_ENGINE_COMMAND_COMMIT_RAW;
                break;
            case FcitxKey_BackSpace:
                command = MSIME_ENGINE_COMMAND_BACKSPACE;
                break;
            case FcitxKey_Delete:
                command = MSIME_ENGINE_COMMAND_DELETE_FORWARD;
                break;
            case FcitxKey_Escape:
                command = MSIME_ENGINE_COMMAND_CANCEL;
                break;
            case FcitxKey_Left:
                command = MSIME_ENGINE_COMMAND_MOVE_LEFT;
                break;
            case FcitxKey_Right:
                command = MSIME_ENGINE_COMMAND_MOVE_RIGHT;
                break;
            case FcitxKey_Home:
                command = MSIME_ENGINE_COMMAND_MOVE_HOME;
                break;
            case FcitxKey_End:
                command = MSIME_ENGINE_COMMAND_MOVE_END;
                break;
            default:
                return false;
            }
            rc = msime_engine_command(s->s, command, &r);
        }
        return finish(ic, rc, r);
    }

  public:
    explicit Engine(Instance *i) : inst(i) {
        inst->inputContextManager().registerProperty("inkflowState", &props);
        deadline = inst->eventLoop().addTimeEvent(CLOCK_MONOTONIC, now(CLOCK_MONOTONIC) + 1000000, 1000,
                                                  [this](EventSourceTime *, uint64_t) {
                                                      fallback();
                                                      return true;
                                                  });
        deadline->setEnabled(false);
        auto *dbusAddon = inst->addonManager().addon("dbus", true);
        if (!dbusAddon)
            return;
        bus = dbusAddon->call<IDBusModule::bus>();
        if (!bus)
            return;
        object = bus->addObject(control, [this](dbus::Message &m) {
            if (m.interface() != iface || shell.empty() || m.sender() != shell)
                return false;
            if (m.member() == "Pick" && m.signature() == "uddu") {
                uint32_t id, row;
                double x, y;
                m >> id >> x >> y >> row;
                if (id == current && id && valid(active.get()) && state(active.get())->view == id &&
                    row < 5 && x >= 0 && x < 1152 && y >= 0 && y < 384) {
                    logTest("pointer request");
                    writeWorker("C\t" + std::to_string(id) + "\t" + std::to_string(x) + "\t" +
                                std::to_string(y) + "\t" + std::to_string(row));
                }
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
        watchShell = watcher->watchService("org.gnome.Shell",
                                           [this](const string &, const string &, const string &owner) {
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
                            ic->inputPanel().reset();
                        }
                        hide();
                        active.unwatch();
                        return;
                    }
                    if (secret(ic)) {
                        cancel(ic);
                        return;
                    }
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
        hide();
        dropWorker();
    }
    void activate(const InputMethodEntry &, InputContextEvent &e) override {
        auto *ic = e.inputContext();
        if (active.get() != ic)
            hide();
        active = ic->watch();
        start();
        bind();
        logTest("activated " + string(ic->frontendName()));
    }
    void deactivate(const InputMethodEntry &, InputContextEvent &e) override {
        auto *ic = e.inputContext();
        cancel(ic);
        if (active.get() == ic)
            active.unwatch();
    }
    void reset(const InputMethodEntry &, InputContextEvent &e) override { cancel(e.inputContext()); }
    void keyEvent(const InputMethodEntry &, KeyEvent &e) override {
        if (e.isRelease())
            return;
        auto *ic = e.inputContext();
        if (!active.get() && ic->hasFocus())
            active = ic->watch();
        if (trace)
            testKeyTime = now(CLOCK_MONOTONIC);
        if (handle(ic, e.key()))
            e.filterAndAccept();
    }
};
class Factory : public AddonFactory {
  public:
    AddonInstance *create(AddonManager *m) override { return new Engine(m->instance()); }
};
} // namespace
FCITX_ADDON_FACTORY_V2(inkflow, Factory);
