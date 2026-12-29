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
  public:
    static constexpr unsigned holdMs = 350;
    enum Edge { Other, Repeat, Toggle, Release, CancelTap, CancelHold };
    void arm(unsigned trigger, bool toggle) { key = trigger; tap = toggle; }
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

// One private worker per action. Closing it invalidates all late replies.
class EditTask {
    using Clock = std::chrono::steady_clock;
    TaskProcess child;
    Clock::time_point deadline;
    std::string pending, value, view, hint, composing, taskId, actionRoute;
    unsigned trigger = 0, level = 0;
    size_t cursor = 0;
    bool finishing = false, handsFree = false, review = false, confirming = false;
    bool dirty = false;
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
    enum Update { None, Preview, Commit, Failed };
    enum Edit { Accept, Back, Remove, Left, Right, Home, End, Letter };
    bool active() const { return trigger != 0; }
    bool reviewing() const { return active() && review; }
    bool held(unsigned key) const { return active() && key == trigger; }
    bool matchesRoute(const std::string &route) const { return active() && actionRoute == route; }
    bool toggled() const { return active() && handsFree && !finishing; }
    const std::string &instruction() const { return hint; }
    bool custom() const { return !view.empty(); }
    std::string display() const {
        if (!review) return value;
        auto text = value;
        text.insert(cursor, composing + "│");
        return text;
    }
    std::string details() const {
        return "{\"raw\":\"\",\"task\":true,\"theme\":" + quote(view) +
            ",\"taskId\":" + quote(taskId) + ",\"preedit\":" + quote(display()) + ",\"level\":" + std::to_string(level) +
            ",\"status\":" + quote(hint) + "}";
    }
    bool start(const TaskProcess::Path &path, unsigned key, bool toggle, const std::string &route) {
        if (active() || !key || route.empty() || route.find_first_of("\r\n") != route.npos ||
            !child.open(path) || !child.sendLine(route)) {
            cancel();
            return false;
        }
        actionRoute = route;
        trigger = key;
        taskId = std::to_string(Clock::now().time_since_epoch().count());
        handsFree = toggle;
        finishing = review = confirming = dirty = false;
        value.clear();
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
#ifndef _WIN32
    // IBus and Fcitx both deliver XKB keysyms.
    bool reviewKey(unsigned sym, InkSession *session, bool chinese) {
        if (!reviewing()) return false;
        if (confirming) return sym != 0xff1b;
        if (session && (converting() || (chinese && sym >= 'a' && sym <= 'z'))) {
            unsigned key = sym;
            if (sym == 0xff08) key = INK_BACK;
            else if (sym == 0xff0d || sym == 0xff8d) key = INK_ENTER;
            else if (sym == 0xff55) key = INK_PREV;
            else if (sym == 0xff56) key = INK_NEXT;
            else if (sym < 32 || sym > 126) return false;
            InkFrame frame{};
            if (ink_live_key(session,key,0,0,0,&frame) != 0) return false;
            if (frame.handled) {
                converted(frame.commit,frame.display,frame.count,[&](unsigned i){return std::string(frame.words[i]);});
                return true;
            }
        }
        switch (sym) {
        case 0xff0d: case 0xff8d: edit(Accept); break;
        case 0xff08: edit(Back); break;
        case 0xffff: edit(Remove); break;
        case 0xff51: edit(Left); break;
        case 0xff53: edit(Right); break;
        case 0xff50: edit(Home); break;
        case 0xff57: edit(End); break;
        default:
            if (sym < 32 || sym > 126) return false;
            edit(Letter, std::string(1,char(sym)));
        }
        return true;
    }
#endif
    Update poll(std::string &text) {
        if (!active()) return None;
        char buf[8192];
        for (int i = 0; i < 4; ++i) {
            if (Clock::now() >= deadline) return fail();
            int n = child.receive(buf, sizeof buf);
            if (!n) break;
            if (n < 0) return fail();
            pending.append(buf, n);
            size_t end;
            while ((end = pending.find('\n')) != std::string::npos) {
                auto msg = pending.substr(0, end);
                pending.erase(0, end + 1);
                if (msg.empty() || msg.size() > 8193 || msg.find('\0') != msg.npos)
                    return fail();
                switch (msg[0]) {
                case 'A': view = msg.substr(1); dirty = true; break;
                case 'I': hint = msg.substr(1); break;
                case 'L':
                    level = 0;
                    for (size_t j=1; j<msg.size(); ++j) {
                        if (msg[j]<'0' || msg[j]>'9') return fail();
                        level = level*10+unsigned(msg[j]-'0');
                        if (level>100) return fail();
                    }
                    dirty |= custom();
                    break;
                case 'P': dirty |= value != msg.substr(1); value = msg.substr(1); break;
                case 'V':
                    if (!finishing || review) return fail();
                    review = dirty = true;
                    value = msg.substr(1);
                    cursor = value.size();
                    level = 0;
                    deadline = Clock::now()+std::chrono::minutes(5);
                    break;
                case 'X': cancel(); text.clear(); return Commit;
                case 'D':
                    if (!finishing || !pending.empty() || (review && !confirming)) return fail();
                    text = review ? std::move(value) : msg.substr(1);
                    value.clear();
                    trigger = 0;
                    child.close();
                    return Commit;
                default: return fail();
                }
            }
            if (pending.size() > 8193) return fail();
        }
        if (!dirty) return None;
        dirty = false;
        text = display();
        return Preview;
    }
  private:
    Update fail() { cancel(); return Failed; }
};
