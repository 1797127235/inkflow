#pragma once
#include <chrono>
#include "../core/input.h"
#include <string>
#include <utility>
#ifdef _WIN32
#include "win_transport.h"
#else
#include "unix_transport.h"
#endif

// A modifier always passes through to the application. The frontend owns
// the physical key, timer, focus and selection, not the gesture transitions.
class ActionGesture {
    unsigned key{};
    bool tap{};
    std::string binding;
  public:
    static constexpr unsigned holdMs = 350;
    enum Edge { Other, Repeat, Toggle, Release, CancelTap, CancelHold };
    void arm(unsigned trigger, bool toggle, const std::string &route) {
        key = trigger;
        tap = toggle;
        binding = route;
    }
    bool matches(const std::string &route) const { return !binding.empty() && binding == route; }
    void reset() { key = 0; }
    bool pending() const { return key != 0; }
    unsigned hold() const { return tap ? 0 : key; }

    Edge event(unsigned trigger, bool up) {
        if (!key || (up && key != trigger)) return Other;
        if (!up && key == trigger) return Repeat;
        reset();
        if (!up) return tap ? CancelTap : CancelHold;
        return tap ? Toggle : Release;
    }
};

// Snapshot for the action script. The editor target stays in the frontend.
struct TaskTarget {
    uint64_t epoch;
    bool rune, preedit, position;
    std::string describe() const {
        return std::string(rune ? "rune" : "auxiliary") + (preedit ? "1" : "0") + (position ? "1" : "0");
    }
};

// One private worker per action. Closing it invalidates all late replies.
class EditTask {
    using Clock = std::chrono::steady_clock;
    TaskProcess child;
    Clock::time_point deadline;
    std::string pending, value, preedit, view, hint, composing, taskId, actionRoute;
    unsigned trigger = 0, level = 0;
    uint64_t owner = 0;
    size_t cursor = 0;
    bool finishing = false, handsFree = false, review = false, confirming = false;
    bool dirty = false, editorChanged = false;
    static std::string quote(const std::string &s) {
        std::string out = "\"";
        for (unsigned char c : s) {
            if (c < 32) continue;
            if (c == '"' || c == '\\') out += '\\';
            out += char(c);
        }
        return out + '"';
    }
    size_t left() const {
        size_t i = cursor;
        if (i) while (--i && (value[i] & 192) == 128) {}
        return i;
    }
    size_t right() const {
        size_t i = cursor;
        if (i < value.size()) while (++i < value.size() && (value[i] & 192) == 128) {}
        return i;
    }
  public:
    enum Update { None, Preview, Commit, Cancelled, Failed };
    struct Result {
        Update kind;
        std::string text;
        bool terminal() const { return kind != None && kind != Preview; }
    };
    static bool canStart(bool blocked, bool composing, bool selected) {
        return !blocked && !composing && !selected;
    }
    enum Edit { Accept, Back, Remove, Left, Right, Home, End, Letter };
    bool active() const { return trigger != 0; }
    bool reviewing() const { return active() && review; }
    bool held(unsigned key) const { return active() && key == trigger; }
    // Revision gates a new launch. An already running toggle belongs to
    // this action and app, even if another project was just published.
    bool matchesRoute(const std::string &route) const {
        return active() && actionRoute == route.substr(0, route.rfind('/'));
    }
    bool toggled() const { return active() && handsFree && !finishing; }
    const std::string &instruction() const { return hint; }
    const std::string &editorText() const { return preedit; }
    bool editorUpdated() const { return editorChanged; }
    bool custom() const { return !view.empty(); }
    std::string display() const {
        if (!review) return value;
        auto text = value;
        text.insert(cursor, composing + "│");
        return text;
    }
    std::string details() const {
        return "{\"raw\":\"\",\"task\":true,\"theme\":" + quote(view) +
            ",\"taskId\":" + quote(taskId) + ",\"overlay\":" + quote(display()) + ",\"level\":" + std::to_string(level) +
            ",\"status\":" + quote(hint) + "}";
    }
    bool start(const TaskProcess::Path &path, unsigned key, bool toggle, const std::string &route, TaskTarget target) {
        if (active()) return false;
        if (!target.epoch || !key || route.empty() || route.find_first_of("\r\n") != route.npos ||
            !child.open(path) || !child.sendLine(target.describe() + " " + route)) {
            cancel();
            return false;
        }
        owner = target.epoch;
        actionRoute = route.substr(0, route.rfind('/'));
        trigger = key;
        taskId = std::to_string(Clock::now().time_since_epoch().count());
        handsFree = toggle;
        finishing = review = confirming = dirty = false;
        value.clear();
        preedit.clear();
        hint.clear();
        composing.clear();
        view.clear();
        level = 0;
        deadline = Clock::now() + std::chrono::seconds(120);
        if (route.rfind("press.", 0) == 0) finish();
        return true;
    }
    void release() { if (!handsFree) finish(); }
    void finish() {
        if (!active() || finishing) return;
        finishing = true;
        deadline = child.send('S') ? Clock::now() + std::chrono::seconds(25) : Clock::now();
    }
    void cancel() {
        trigger = 0;
        pending.clear();
        composing.clear();
        value.clear();
        preedit.clear();
        child.close();
    }
    void edit(Edit op, const std::string &insert = {}) {
        if (!reviewing() || confirming) return;
        switch (op) {
        case Accept:
            if (!composing.empty()) return;
            confirming = true;
            deadline = child.send('C') ? Clock::now()+std::chrono::seconds(2) : Clock::now();
            return;
        case Back: { auto p = left(); value.erase(p, cursor-p); cursor = p; break; }
        case Remove: value.erase(cursor, right()-cursor); break;
        case Left: cursor = left(); break;
        case Right: cursor = right(); break;
        case Home: cursor = 0; break;
        case End: cursor = value.size(); break;
        case Letter:
            if (value.size()+insert.size() <= 8192) {
                value.insert(cursor, insert);
                cursor += insert.size();
            }
            break;
        }
        dirty = true;
    }
    // During review, normal Rime conversion targets the pending text. Only
    // an explicit confirmation after conversion may reach the application.
    bool converting() const { return !composing.empty(); }
    template<typename Word> void converted(const std::string &commit, const std::string &raw,
                                           unsigned count, Word word) {
        edit(Letter,commit);
        composing = raw;
        for (unsigned i=0; i<count; ++i) composing += " " + std::to_string(i+1) + word(i);
    }
    template<typename Convert>
    bool reviewKey(unsigned key, const std::string &text, bool chinese, Convert convert) {
        if (!reviewing() || key == INK_ESC) return false;
        if (confirming) return true;
        const bool ascii = text.size() == 1 && text[0] >= 32 && text[0] <= 126;
        const bool command = key == INK_BACK || key == INK_ENTER || key == INK_PREV || key == INK_NEXT;
        if ((converting() && (command || ascii)) ||
            (chinese && ascii && text[0] >= 'a' && text[0] <= 'z')) {
            if (convert(ascii ? unsigned(text[0]) : key)) return true;
        }
        if (converting()) return true;
        switch (key) {
        case INK_ENTER: edit(Accept); break;
        case INK_BACK: edit(Back); break;
        case INK_DELETE: edit(Remove); break;
        case INK_LEFT: edit(Left); break;
        case INK_RIGHT: edit(Right); break;
        case INK_HOME: edit(Home); break;
        case INK_END: edit(End); break;
        default: if (!text.empty()) edit(Letter, text);
        }
        return true;
    }
    Result poll(uint64_t epoch, bool writable) {
        if (!active()) return {None, {}};
        if (!writable || owner != epoch) {
            cancel();
            return {Cancelled, {}};
        }
        Result result{None, {}};
        result.kind = receive(result.text);
        if (result.terminal()) cancel();
        return result;
    }
  private:
    Update receive(std::string &text) {
        if (!active()) return None;
        editorChanged = false;
        char buf[8192];
        for (int i = 0; i < 4; ++i) {
            if (Clock::now() >= deadline) return Failed;
            int n = child.receive(buf, sizeof buf);
            if (!n) break;
            if (n < 0) return Failed;
            pending.append(buf, n);
            size_t end;
            while ((end = pending.find('\n')) != std::string::npos) {
                auto msg = pending.substr(0, end);
                pending.erase(0, end + 1);
                if (msg.empty() || msg.size() > 8193 || msg.find('\0') != msg.npos)
                    return Failed;
                switch (msg[0]) {
                case 'A': view = msg.substr(1); dirty = true; break;
                case 'I': hint = msg.substr(1); break;
                case 'L':
                    level = 0;
                    for (size_t j=1; j<msg.size(); ++j) {
                        if (msg[j]<'0' || msg[j]>'9') return Failed;
                        level = level*10+unsigned(msg[j]-'0');
                        if (level>100) return Failed;
                    }
                    dirty |= custom();
                    break;
                case 'O': dirty |= value != msg.substr(1); value = msg.substr(1); break;
                case 'P':
                    if (preedit != msg.substr(1)) {
                        preedit = msg.substr(1);
                        editorChanged = dirty = true;
                    }
                    break;
                case 'V':
                    if (!finishing || review) return Failed;
                    review = dirty = true;
                    editorChanged |= !preedit.empty();
                    preedit.clear();
                    value = msg.substr(1);
                    cursor = value.size();
                    level = 0;
                    deadline = Clock::now()+std::chrono::minutes(5);
                    break;
                case 'X': return Cancelled;
                case 'D':
                    if (!finishing || !pending.empty() || (review && !confirming)) return Failed;
                    text = review ? std::move(value) : msg.substr(1);
                    return Commit;
                default: return Failed;
                }
            }
            if (pending.size() > 8193) return Failed;
        }
        if (!dirty) return None;
        dirty = false;
        text = display();
        return Preview;
    }
};
