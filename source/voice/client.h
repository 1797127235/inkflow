#pragma once
#include <chrono>
#include <string>
#include <utility>
#ifdef _WIN32
#include "win_transport.h"
#else
#include "unix_transport.h"
#endif

// A modifier always passes through to the application. The frontend owns
// the physical key, timer, focus and selection, not the gesture transitions.
class VoiceGesture {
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

// One active utterance per host. Only a released key can authorize a final
// result. Cancelling discards the channel, including any already queued reply.
class Dictation {
    using Clock = std::chrono::steady_clock;
    VoiceProcess child;
    Clock::time_point deadline;
    std::string pending;
    unsigned trigger = 0;
    bool finishing = false, handsFree = false;

  public:
    enum Update { None, Ready, Preview, Commit, Failed };
    bool active() const { return trigger != 0; }
    bool held(unsigned key) const { return active() && key == trigger; }
    bool toggled() const { return active() && handsFree; }
    bool start(const VoiceProcess::Path &path, unsigned key, bool toggle) {
        if (active() || !key || !child.open(path) || !child.send('B')) {
            cancel();
            return false;
        }
        trigger = key;
        handsFree = toggle;
        finishing = false;
        deadline = Clock::now() + std::chrono::seconds(120);
        return true;
    }
    void release() { if (!handsFree) finish(); }
    void finish() {
        if (!active() || finishing) return;
        finishing = true;
        deadline = child.send('S') ? Clock::now() + std::chrono::seconds(12) : Clock::now();
    }
    void cancel() {
        trigger = 0;
        pending.clear();
        child.close();
    }
    Update poll(std::string &text) {
        if (!active()) return None;
        Update update = None;
        char buf[8192];
        for (int i = 0; i < 4 && Clock::now() < deadline; ++i) {
            int n = child.receive(buf, sizeof buf);
            if (n == 0) return update;
            if (n < 0) break;
            pending.append(buf, n);
            size_t end;
            while ((end = pending.find('\n')) != std::string::npos) {
                auto msg = pending.substr(0, end);
                pending.erase(0, end + 1);
                if (msg.empty() || msg.size() > 8193 || msg.find('\0') != msg.npos)
                    return fail();
                text = msg.substr(1);
                switch (msg[0]) {
                case 'R': update = Ready; break;
                case 'P': update = Preview; break;
                case 'D':
                    if (!finishing || !pending.empty()) return fail();
                    trigger = 0;
                    return Commit;
                default: return fail();
                }
            }
            if (pending.size() > 8193) break;
            if (i == 3) return update;
        }
        return fail();
    }
  private:
    Update fail() { cancel(); return Failed; }
};
