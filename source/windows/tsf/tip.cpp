#include "com.h"
#include <commctrl.h>
#include "../../voice/client.h"
#include "../ipc/status.h"
#include "preferences.h"
#include "../panel/panel.h"
#include <inputscope.h>
#include <functional>
#include <utility>

namespace {
class Edit final : public Object<ITfEditSession> {
    std::function<HRESULT(TfEditCookie)> action;
  public:
    explicit Edit(std::function<HRESULT(TfEditCookie)> fn) : action(std::move(fn)) {}
    HRESULT STDMETHODCALLTYPE DoEditSession(TfEditCookie cookie) override {
        try {
            return action(cookie);
        } catch (...) {
            return E_FAIL;
        }
    }
};

template<class F>
HRESULT edit(ITfContext *ctx, TfClientId client, DWORD flags, F action) noexcept {
    try {
        ComPtr<Edit> task;
        task.Attach(new Edit(std::move(action)));
        HRESULT result = E_FAIL;
        if (!(flags & TF_ES_READ))
            flags |= TF_ES_READWRITE;
        auto hr = ctx->RequestEditSession(client, task.Get(), flags, &result);
        return FAILED(hr) ? hr : result;
    } catch (...) {
        return E_OUTOFMEMORY;
    }
}

bool blockedControl() {
    // Win32 password controls and TSF input scopes are independent signals.
    HWND focus = GetFocus();
    if (focus) {
        wchar_t name[64]{};
        GetClassNameW(focus, name, ARRAYSIZE(name));
        if ((!_wcsicmp(name, L"Edit") || !_wcsnicmp(name, L"RichEdit", 8)) &&
            ((GetWindowLongPtrW(focus, GWL_STYLE) & (ES_PASSWORD | ES_READONLY)) ||
             SendMessageW(focus, EM_GETPASSWORDCHAR, 0, 0)))
            return true;
    }
    return false;
}

bool restricted(ITfContext *ctx) {
    TF_STATUS status{};
    if (!ctx || blockedControl() || FAILED(ctx->GetStatus(&status)) || (status.dwDynamicFlags & TF_SD_READONLY))
        return true;
    ComPtr<ITfCompartmentMgr> manager;
    if (SUCCEEDED(ctx->QueryInterface(IID_PPV_ARGS(manager.GetAddressOf())))) {
        for (auto id : {GUID_COMPARTMENT_KEYBOARD_DISABLED, GUID_COMPARTMENT_EMPTYCONTEXT}) {
            ComPtr<ITfCompartment> flag;
            VARIANT v{};
            if (SUCCEEDED(manager->GetCompartment(id, flag.GetAddressOf())) &&
                flag && flag->GetValue(&v) == S_OK) {
                bool disabled = v.vt == VT_I4 && v.lVal;
                VariantClear(&v);
                if (disabled)
                    return true;
            }
        }
    }
    return false;
}

bool sensitive(ITfContext *ctx, TfEditCookie cookie, ITfRange *selection, bool smart) {
    static constexpr GUID scopeId{0x1713dd5a,0x68e7,0x4a5b,{0x9a,0xf6,0x59,0x2a,0x59,0x5c,0x77,0x8d}};
    ComPtr<ITfReadOnlyProperty> property;
    if (FAILED(ctx->GetAppProperty(scopeId, property.GetAddressOf())) || !property)
        return false;
    VARIANT value{};
    bool block = false;
    if (property->GetValue(cookie, selection, &value) == S_OK && value.vt == VT_UNKNOWN && value.punkVal) {
        ComPtr<ITfInputScope> scope;
        if (SUCCEEDED(value.punkVal->QueryInterface(IID_PPV_ARGS(scope.GetAddressOf())))) {
            InputScope *items{};
            UINT count{};
            if (SUCCEEDED(scope->GetInputScopes(&items, &count))) {
                for (UINT i = 0; i < count; ++i) {
                    auto v = items[i];
                    if (smart && (v == IS_URL || v == IS_EMAIL_SMTPEMAILADDRESS ||
                                  v == IS_NUMBER || v == IS_DIGITS || v == IS_TELEPHONE_FULLTELEPHONENUMBER))
                        block = true;
                    if (v == IS_PASSWORD || v == IS_PRIVATE || v == IS_NUMERIC_PASSWORD ||
                        v == IS_NUMERIC_PIN || v == IS_ALPHANUMERIC_PIN || v == IS_ALPHANUMERIC_PIN_SET)
                        block = true;
                }
            }
            CoTaskMemFree(items);
        }
    }
    VariantClear(&value);
    return block;
}

// A document can change between a focus notification and the async write
// lock. Only remove our own preedit, never text the application replaced it with.
HRESULT discard(ITfComposition *comp, TfEditCookie cookie, const std::wstring &expected) {
    ComPtr<ITfRange> range;
    if (!expected.empty() && SUCCEEDED(comp->GetRange(range.GetAddressOf())) && range) {
        wchar_t buffer[1024];
        ULONG got{};
        if (expected.size() < ARRAYSIZE(buffer) &&
            SUCCEEDED(range->GetText(cookie, 0, buffer, ARRAYSIZE(buffer), &got)) &&
            got == expected.size() && expected.compare(0, got, buffer, got) == 0)
            range->SetText(cookie, 0, L"", 0);
    }
    return comp->EndComposition(cookie);
}

class Tip final : public Object<ITfTextInputProcessorEx, ITfKeyEventSink, ITfThreadMgrEventSink,
                                ITfCompositionSink, ITfThreadFocusSink, ITfTextEditSink, ITfTextLayoutSink> {
    ComPtr<ITfThreadMgr> manager;
    ComPtr<ITfContext> context;
    ComPtr<ITfComposition> composition;
    TfClientId client{};
    DWORD cookie = TF_INVALID_COOKIE;
    DWORD threadCookie = TF_INVALID_COOKIE;
    bool chinese = true;
    bool editing = false;
    bool keysAdvised = false;
    bool supported = false;
    uint64_t revision{}, pendingLayout{};
    Preferences prefs;
    DeleteConfirmation removal;
    Client engine;
    Panel panel;

    DWORD editSink = TF_INVALID_COOKIE, layoutSink = TF_INVALID_COOKIE;
    Frame lastPage;
    ULONGLONG announced{};
    status::Mode lastMode = status::Idle;

    Dictation voice;
    NativePanel voicePanel;
    HWND speechTimer{}, speechOwner{};
    ComPtr<ITfRange> speechCaret;
    ComPtr<ITfContext> waitingModifier;
    VoiceGesture gesture;
    RECT speechAnchor{};

    void stopVoice() {
        waitingModifier.Reset();
        gesture.reset();
        if (voice.active()) voice.cancel();
        speechCaret.Reset();
        voicePanel.hide();
        if (speechTimer) {
            KillTimer(speechTimer, 1);
            RemoveWindowSubclass(speechTimer, voiceEvents, 1);
            DestroyWindow(std::exchange(speechTimer, nullptr));
        }
    }

    static LRESULT CALLBACK voiceEvents(HWND w, UINT msg, WPARAM key, LPARAM data,
                                        UINT_PTR, DWORD_PTR ptr) {
        if (msg != WM_TIMER || key != 1)
            return DefSubclassProc(w, msg, key, data);
        ComPtr<Tip> tip(reinterpret_cast<Tip *>(ptr));
        try { tip->pollVoice(); } catch (...) { tip->cancel(); }
        return 0;
    }

    bool voiceFocused(ITfContext *ctx) {
        ComPtr<ITfDocumentMgr> doc;
        ComPtr<ITfContext> top;
        return ctx && manager && !engine.privateMode && !restricted(ctx) &&
            GetFocus() == speechOwner && manager->GetFocus(doc.GetAddressOf()) == S_OK && doc &&
            doc->GetTop(top.GetAddressOf()) == S_OK && top.Get() == ctx;
    }

    void showVoice(std::wstring text) {
        if (text.size() > 38) {
            size_t start = text.size() - 36;
            if (IS_LOW_SURROGATE(text[start])) ++start;
            text = L"…" + text.substr(start);
        }
        voicePanel.showText(GetAncestor(speechOwner, GA_ROOT), speechAnchor, L"  " + text + L"  ");
    }

    bool armSpeech(UINT delay) {
        if (!speechTimer) {
            speechTimer = CreateWindowExW(0, L"STATIC", L"", 0, 0, 0, 0, 0, HWND_MESSAGE,
                                          nullptr, module, nullptr);
            if (!speechTimer || !SetWindowSubclass(speechTimer, voiceEvents, 1, DWORD_PTR(this)))
                return false;
        }
        return SetTimer(speechTimer, 1, delay, nullptr) != 0;
    }

    static bool otherModifierDown(unsigned key) {
        for (unsigned k : {VK_LCONTROL, VK_RCONTROL, VK_LMENU, VK_RMENU, VK_LSHIFT, VK_RSHIFT, VK_LWIN, VK_RWIN})
            if (k != key && (GetKeyState(k) & 0x8000)) return true;
        return false;
    }

    HRESULT startListening(ITfContext *ctx, TfEditCookie ec, unsigned vk, bool toggle) {
        speechOwner = GetFocus();
        if (!speechOwner || !voiceFocused(ctx)) return S_FALSE;
        TF_SELECTION sel{};
        ULONG found{};
        if (ctx->GetSelection(ec, TF_DEFAULT_SELECTION, 1, &sel, &found) != S_OK || !found)
            return S_FALSE;
        ComPtr<ITfRange> caret;
        caret.Attach(sel.range);
        BOOL empty{};
        if (!caret || caret->IsEmpty(ec, &empty) != S_OK || !empty ||
            sensitive(ctx, ec, caret.Get(), false)) return S_FALSE;
        ComPtr<ITfContextView> view;
        BOOL clipped{};
        if (ctx->GetActiveView(view.GetAddressOf()) != S_OK || !view ||
            view->GetTextExt(ec, caret.Get(), &speechAnchor, &clipped) != S_OK || clipped ||
            speechAnchor.bottom <= speechAnchor.top) {
            POINT p{};
            if (!GetCaretPos(&p) || !ClientToScreen(speechOwner, &p)) GetCursorPos(&p);
            speechAnchor = {p.x, p.y, p.x + 1, p.y + 18};
        }
        wchar_t path[4096]{};
        DWORD n = GetModuleFileNameW(module, path, ARRAYSIZE(path));
        if (!n || n >= ARRAYSIZE(path)) return E_FAIL;
        std::wstring worker(path);
        worker.resize(worker.find_last_of(L'\\') + 1);
        worker += L"voice\\InkFlow-Voice.exe";
        if (!armSpeech(20) || !voice.start(worker, vk, toggle)) {
            stopVoice();
            MessageBeep(MB_ICONWARNING);
            return E_FAIL;
        }
        speechCaret = caret;
        context = ctx;
        observe();
        auto language = prefs.uiLanguage();
        showVoice(language == "en" ? L"Opening microphone…" :
                  language == "zh-TW" ? L"正在開啟麥克風…" : L"正在打开麦克风…");
        return S_OK;
    }

    void pollVoice() {
        if (auto holdKey = gesture.hold(); waitingModifier && holdKey) {
            auto ctx = std::move(waitingModifier);
            prefs.refresh(chinese);
            if (editing || composition || !voiceFocused(ctx.Get()) || prefs.voiceAction(holdKey) != startVoice ||
                !(GetKeyState(holdKey) & 0x8000) || otherModifierDown(holdKey)) {
                stopVoice();
                return;
            }
            auto hr = edit(ctx.Get(), client, TF_ES_READ | TF_ES_SYNC, [this, ctx, holdKey](TfEditCookie ec) {
                return startListening(ctx.Get(), ec, holdKey, false);
            });
            if (hr != S_OK) stopVoice();
            return;
        }
        if (editing || !voice.active()) return;
        auto ctx = context;
        if (!voiceFocused(ctx.Get())) { cancel(); return; }
        std::string text;
        auto event = voice.poll(text);
        if (event == Dictation::None) return;
        if (event == Dictation::Ready) {
            auto language = prefs.uiLanguage();
            showVoice(language == "en" ? L"Listening…" :
                      language == "zh-TW" ? L"正在聽寫…" : L"正在听写…");
            return;
        }
        wchar_t buffer[8192];
        int n = MultiByteToWideChar(CP_UTF8, MB_ERR_INVALID_CHARS, text.data(), int(text.size()),
                                    buffer, ARRAYSIZE(buffer));
        if (event == Dictation::Failed || (!text.empty() && !n)) {
            cancel();
            MessageBeep(MB_ICONWARNING);
            return;
        }
        std::wstring words(buffer, n);
        if (event == Dictation::Preview) {
            if (!words.empty()) showVoice(words);
            return;
        }
        KillTimer(speechTimer, 1);
        if (words.empty()) { cancel(); return; }
        // A delayed lock may run after a focus change, cancellation or a new key.
        auto id = revision;
        ComPtr<Tip> keep(this);
        auto hr = edit(ctx.Get(), client, TF_ES_ASYNCDONTCARE,
            [this, keep, ctx, id, words = std::move(words)](TfEditCookie ec) -> HRESULT {
                if (revision != id || !speechCaret || ctx.Get() != context.Get()) return S_FALSE;
                TF_SELECTION sel{};
                ULONG found{};
                if (!voiceFocused(ctx.Get()) || ctx->GetSelection(ec, TF_DEFAULT_SELECTION, 1,
                    &sel, &found) != S_OK || !found) { cancel(); return S_FALSE; }
                ComPtr<ITfRange> range;
                range.Attach(sel.range);
                LONG a{}, b{};
                if (!range || sensitive(ctx.Get(), ec, range.Get(), false) ||
                    range->CompareStart(ec, speechCaret.Get(), TF_ANCHOR_START, &a) != S_OK ||
                    range->CompareEnd(ec, speechCaret.Get(), TF_ANCHOR_END, &b) != S_OK || a || b) {
                    cancel();
                    return S_FALSE;
                }
                ComPtr<ITfInsertAtSelection> insert;
                if (FAILED(ctx.As(&insert))) { cancel(); return E_FAIL; }
                editing = true;
                auto result = insert->InsertTextAtSelection(ec, TF_IAS_NOQUERY, words.c_str(),
                                                             LONG(words.size()), nullptr);
                editing = false;
                reset();
                return result;
            });
        if (FAILED(hr)) cancel();
    }

    void announce(bool flash = false, bool play = false) {
        if (!supported || !manager) return;
        auto mode = engine.privateMode ? (chinese ? status::PrivateChinese : status::PrivateEnglish)
                                       : (chinese ? status::Chinese : status::English);
        auto now = GetTickCount64();
        if (flash || lastMode != mode || now - announced >= 1000) {
            status::publish(mode, flash, play);
            lastMode = mode;
            announced = now;
        }
    }

    void focus(bool active) {
        lastMode = status::Idle;
        if (!active) {
            status::publish(status::Idle);
            cancel();
            // TSF is loaded separately in each application. Don't retain a
            // second idle model when dictating in another application.
            voice.cancel();
        } else if (supported && manager) {
            try {
                if (!composition) prefs.refresh(chinese);
                announce();
            } catch (...) {}
        }
    }

    void observe() {
        ComPtr<ITfSource> src;
        if (SUCCEEDED(context.As(&src))) {
            src->AdviseSink(__uuidof(ITfTextEditSink), static_cast<ITfTextEditSink *>(this), &editSink);
            src->AdviseSink(__uuidof(ITfTextLayoutSink), static_cast<ITfTextLayoutSink *>(this), &layoutSink);
        }
    }

    void detach(bool deferHide = false) {
        auto old = std::move(context);
        composition.Reset();
        lastPage = {};
        ++revision;
        if (!deferHide) panel.hide();
        DWORD a = std::exchange(editSink, TF_INVALID_COOKIE);
        DWORD b = std::exchange(layoutSink, TF_INVALID_COOKIE);
        ComPtr<ITfSource> src;
        if (old && SUCCEEDED(old.As(&src))) {
            if (a != TF_INVALID_COOKIE) src->UnadviseSink(a);
            if (b != TF_INVALID_COOKIE) src->UnadviseSink(b);
        }
    }

    void reset() {
        stopVoice();
        removal = {};
        prefs.released(0, 0, true);
        detach();
        engine.reset();
    }
    void cancel(DWORD flags = TF_ES_ASYNCDONTCARE) {
        auto old = composition;
        auto ctx = context;
        auto expected = std::move(lastPage.display);
        reset();
        // A delayed cancellation may touch only the detached composition.
        if (old && ctx)
            edit(ctx.Get(), client, flags, [old, expected = std::move(expected)](TfEditCookie ec) {
                return discard(old.Get(), ec, expected);
            });
    }
    bool canPlay(ITfContext *ctx) {
        return prefs.soundEnabled && !engine.privateMode && edit(ctx, client, TF_ES_READ | TF_ES_SYNC,
            [ctx](TfEditCookie ec) -> HRESULT {
                TF_SELECTION sel{};
                ULONG found{};
                if (ctx->GetSelection(ec, TF_DEFAULT_SELECTION, 1, &sel, &found) != S_OK || !found)
                    return S_FALSE;
                ComPtr<ITfRange> range;
                range.Attach(sel.range);
                return range && !sensitive(ctx, ec, range.Get(), false) ? S_OK : S_FALSE;
            }) == S_OK;
    }

    unsigned key(ITfContext *ctx, WPARAM vk, bool test = false) {
        auto down = [](int k) { return (GetKeyState(k) & 0x8000) != 0; };
        if (editing || !manager || !supported || restricted(ctx))
            return 0;
        try {
            bool active = context.Get() == ctx && composition;
            if (!active)
                prefs.refresh(chinese);
            announce();
            unsigned mods = unsigned(down(VK_CONTROL)) | (unsigned(down(VK_MENU)) << 1) |
                (unsigned(down(VK_LWIN) || down(VK_RWIN)) << 2) | (unsigned(down(VK_SHIFT)) << 3);
            const ShortcutState state{active, !lastPage.words.empty(), lastPage.tool,
                                      active && lastPage.url, lastPage.calculator};
            auto code = prefs.key(vk, state, chinese, mods, GetKeyState(VK_CAPITAL) & 1);
            // A passed-through key has no subsequent OnKeyDown. Send only a
            // feedback category, after checking the focused field read-only.
            if (test && !code && !(mods & 7) && textKey(vk) && canPlay(ctx))
                status::press(vk == VK_RETURN ? status::Press::Enter :
                              vk == VK_BACK || vk == VK_DELETE ? status::Press::Erase : status::Press::Text);
            return (code == startVoice || code == toggleVoice) && engine.privateMode ? 0 : code;
        } catch (...) {
            return 0;
        }
    }

    void switchLanguage(ITfContext *ctx) {
        if (composition && context.Get() == ctx && pendingAction(prefs.pending)) {
            editing = true;
            edit(ctx, client, TF_ES_SYNC, [this, ctx](TfEditCookie ec) {
                return process(ctx, ec, pendingAction(prefs.pending));
            });
            editing = false;
        }
        cancel();
        chinese = !chinese;
        announce(true, canPlay(ctx));
        if (!engine.privateMode)
            prefs.saveMode(chinese);
    }

    HRESULT replace(ITfContext *ctx, TfEditCookie ec, const std::wstring &text,
                    unsigned caret, bool finish, Frame &page) {
        if (!composition) {
            ComPtr<ITfInsertAtSelection> insert;
            ComPtr<ITfContextComposition> owner;
            ComPtr<ITfRange> here;
            if (FAILED(ctx->QueryInterface(IID_PPV_ARGS(insert.GetAddressOf()))) ||
                FAILED(ctx->QueryInterface(IID_PPV_ARGS(owner.GetAddressOf()))) ||
                FAILED(insert->InsertTextAtSelection(ec, TF_IAS_QUERYONLY, L"", 0, here.GetAddressOf())) ||
                !here || FAILED(owner->StartComposition(ec, here.Get(), this, composition.GetAddressOf())) ||
                !composition)
                return E_FAIL;
            context = ctx;
            observe();
        }
        auto current = composition;
        ComPtr<ITfRange> range;
        if (FAILED(current->GetRange(range.GetAddressOf())) || !range ||
            FAILED(range->SetText(ec, 0, text.c_str(), LONG(text.size()))))
            return E_FAIL;

        auto length = text.size();
        if (!finish) {
            lastPage = std::move(page);
            lastPage.commit.clear();
        }
        LONG moved{};
        if (FAILED(range->Collapse(ec, TF_ANCHOR_END)))
            return E_FAIL;
        if (caret < length) {
            LONG delta = LONG(caret) - LONG(length);
            if (FAILED(range->ShiftStart(ec, delta, &moved, nullptr)) || moved != delta ||
                FAILED(range->Collapse(ec, TF_ANCHOR_START)))
                return E_FAIL;
        }
        TF_SELECTION selection{range.Get(), {TF_AE_NONE, FALSE}};
        if (FAILED(ctx->SetSelection(ec, 1, &selection)) || current.Get() != composition.Get())
            return E_FAIL;
        if (finish) {
            const bool committed = !text.empty() && page.display.empty() && !lastPage.words.empty();
            detach(committed);
            const auto id = revision;
            auto hr = current->EndComposition(ec);
            if (committed && id == revision) {
                if (hr == S_OK) panel.commit();
                else panel.hide();
            }
            return hr;
        }
        ++revision;
        locate(ctx, ec, range.Get());
        return S_OK;
    }

    void locate(ITfContext *ctx, TfEditCookie ec, ITfRange *caret) {
        auto viewId = revision;
        HWND window{};
        RECT pos{};
        BOOL clipped{};
        ComPtr<ITfContextView> view;
        if (SUCCEEDED(ctx->GetActiveView(view.GetAddressOf())) && view) {
            view->GetWnd(&window);
            auto hr = view->GetTextExt(ec, caret, &pos, &clipped);
            if (viewId != revision) return;
            // An invisible document reports a successful all-zero rectangle.
            // Do not move its popup to a stale system caret or viewport corner.
            if (hr == S_OK && (clipped || pos.bottom <= pos.top)) {
                panel.hide();
                return;
            }
            if (hr != S_OK) pos = {};
        }
        if (!window)
            window = GetFocus();
        if (pos.bottom <= pos.top) {
            GUITHREADINFO info{};
            info.cbSize = sizeof(info);
            if (window && GetGUIThreadInfo(GetCurrentThreadId(), &info) && info.hwndCaret &&
                GetAncestor(info.hwndCaret, GA_ROOT) == GetAncestor(window, GA_ROOT)) {
                pos = info.rcCaret;
                MapWindowPoints(info.hwndCaret, nullptr, reinterpret_cast<POINT *>(&pos), 2);
            }
            // Without a reliable anchor, wait for the next TSF layout change.
        }
        if (viewId != revision) return;
        if (pos.bottom <= pos.top) {
            panel.hide();
            return;
        }
        panel.show(window ? GetAncestor(window, GA_ROOT) : nullptr, pos, lastPage, module,
            [this, viewId](uint64_t token, unsigned row) { pick(viewId, token, row); });
    }

    void pick(uint64_t viewId, uint64_t token, unsigned row) {
        if (editing || !composition || !context || viewId != revision)
            return;
        // Clicks may run after a key, focus change or deactivation. Hold the COM
        // objects until TSF grants the write lock and recheck the focused document.
        ComPtr<Tip> keep(this);
        auto ctx = context;
        edit(ctx.Get(), client, TF_ES_ASYNCDONTCARE,
             [this, keep, ctx, viewId, token, row](TfEditCookie ec) -> HRESULT {
            if (viewId != revision || !manager || editing || !composition ||
                ctx.Get() != context.Get() || restricted(ctx.Get()))
                return S_FALSE;
            ComPtr<ITfDocumentMgr> doc;
            ComPtr<ITfContext> top;
            if (manager->GetFocus(doc.GetAddressOf()) != S_OK || !doc ||
                doc->GetTop(top.GetAddressOf()) != S_OK || top.Get() != ctx.Get())
                return S_FALSE;
            editing = true;
            HRESULT result = E_FAIL;
            try {
                if (row == Panel::Previous || row == Panel::Next)
                    result = process(ctx.Get(), ec, row == Panel::Previous ? INK_PREV : INK_NEXT, token);
                else
                    result = process(ctx.Get(), ec, INK_PICK, token, row);
            } catch (...) {}
            editing = false;
            if (FAILED(result))
                cancel();
            return result;
        });
    }

    HRESULT process(ITfContext *ctx, TfEditCookie ec, unsigned code,
                    uint64_t token = 0, unsigned row = 0) {
        TF_SELECTION sel{};
        ULONG found{};
        if (ctx->GetSelection(ec, TF_DEFAULT_SELECTION, 1, &sel, &found) != S_OK || !found)
            return E_FAIL;
        ComPtr<ITfRange> selected;
        selected.Attach(sel.range);
        if (!selected || blockedControl() || sensitive(ctx, ec, selected.Get(), prefs.smart))
            return E_FAIL;
        if (composition) {
            ComPtr<ITfRange> range;
            LONG start{}, end{};
            if (FAILED(composition->GetRange(range.GetAddressOf())) || !range ||
                FAILED(selected->CompareStart(ec, range.Get(), TF_ANCHOR_START, &start)) ||
                FAILED(selected->CompareEnd(ec, range.Get(), TF_ANCHOR_END, &end)) ||
                start < 0 || end > 0)
                return E_FAIL;
        }
        if (code == pickSecond || code == pickThird) {
            token = lastPage.token;
            row = pickRow(code);
            if (!token || row >= lastPage.words.size())
                return S_OK;
            code = INK_PICK;
        } else if (code == INK_REMOVE || code == INK_FIRST || code == INK_LAST) {
            token = lastPage.token;
            row = lastPage.selected;
            if (!token || !(lastPage.actions & (code == INK_REMOVE ? INK_CAN_REMOVE : INK_CAN_EDGE)))
                return S_OK;
            if (code == INK_REMOVE && !removal.confirm(token, GetTickCount64())) {
                MessageBeep(MB_ICONWARNING);
                return S_OK;
            }
        }
        removal = {};
        engine.shift = code != INK_PICK && (GetKeyState(VK_SHIFT) & 0x8000);
        engine.paired = prefs.paired && !engine.privateMode;
        Frame page;
        if (!engine.key(module, code, page, token, row, prefs.application()))
            return E_FAIL;
        if (!page.handled)
            return S_FALSE;
        page.native = prefs.native;
        if (page.display.empty() && page.commit.empty() && !composition)
            return S_OK;
        if (!page.commit.empty() || page.display.empty()) {
            auto hr = replace(ctx, ec, page.commit, unsigned(page.commit.size()) - page.trailing, true, page);
            if (FAILED(hr))
                return hr;
        }
        if (!page.display.empty())
            return replace(ctx, ec, page.display, page.caret, false, page);
        return S_OK;
    }

  public:
    ~Tip() { stopVoice(); }
    HRESULT STDMETHODCALLTYPE QueryInterface(REFIID id, void **out) override {
        return Object::QueryInterface(id == __uuidof(ITfTextInputProcessor)
                                      ? __uuidof(ITfTextInputProcessorEx) : id, out);
    }
    HRESULT STDMETHODCALLTYPE Activate(ITfThreadMgr *mgr, TfClientId id) override {
        return ActivateEx(mgr, id, 0);
    }
    HRESULT STDMETHODCALLTYPE ActivateEx(ITfThreadMgr *mgr, TfClientId id, DWORD flags) override {
        if (!mgr || manager)
            return E_UNEXPECTED;
        ComPtr<ITfKeystrokeMgr> keys;
        ComPtr<ITfSource> source;
        if (FAILED(mgr->QueryInterface(IID_PPV_ARGS(keys.GetAddressOf()))) ||
            FAILED(mgr->QueryInterface(IID_PPV_ARGS(source.GetAddressOf()))))
            return E_NOINTERFACE;
        supported = !(flags & (TF_TMF_SECUREMODE | TF_TMF_UIELEMENTENABLEDONLY | TF_TMF_IMMERSIVEMODE));
        manager = mgr;
        client = id;
        auto hr = source->AdviseSink(__uuidof(ITfThreadMgrEventSink),
                                     static_cast<ITfThreadMgrEventSink *>(this), &cookie);
        if (SUCCEEDED(hr)) {
            source->AdviseSink(__uuidof(ITfThreadFocusSink),
                               static_cast<ITfThreadFocusSink *>(this), &threadCookie);
            hr = keys->AdviseKeyEventSink(id, this, TRUE);
            keysAdvised = SUCCEEDED(hr);
        }
        if (FAILED(hr))
            Deactivate();
        else if (GetFocus())
            focus(true);
        return hr;
    }
    HRESULT STDMETHODCALLTYPE Deactivate() override {
        if (manager) {
            focus(false);
            ComPtr<ITfKeystrokeMgr> keys;
            ComPtr<ITfSource> source;
            if (keysAdvised && SUCCEEDED(manager.As(&keys)))
                keys->UnadviseKeyEventSink(client);
            keysAdvised = false;
            if (SUCCEEDED(manager.As(&source))) {
                if (threadCookie != TF_INVALID_COOKIE)
                    source->UnadviseSink(threadCookie);
                if (cookie != TF_INVALID_COOKIE)
                    source->UnadviseSink(cookie);
            }
            threadCookie = TF_INVALID_COOKIE;
            cookie = TF_INVALID_COOKIE;
            manager.Reset();
        }
        return S_OK;
    }

    HRESULT STDMETHODCALLTYPE OnTestKeyDown(ITfContext *ctx, WPARAM vk, LPARAM flags, BOOL *eat) override {
        // TSF never calls OnKeyDown for a passed-through modifier. Arm only
        // the timer here and let the application receive both modifier edges.
        const auto mod = Preferences::modifier(vk, flags);
        const auto edge = gesture.event(mod, false);
        if (edge == VoiceGesture::Repeat) { *eat = FALSE; return S_OK; }
        if (edge == VoiceGesture::CancelTap) waitingModifier.Reset();
        if (edge == VoiceGesture::CancelHold) {
            if (waitingModifier) stopVoice();
            else if (vk != VK_ESCAPE) cancel();
        }
        if (speechCaret) {
            if (mod && voice.toggled() && voice.held(mod) && !otherModifierDown(mod)) {
                gesture.arm(mod, true);
                *eat = FALSE;
                return S_OK;
            }
            if ((!mod && voice.held(unsigned(vk))) || vk == VK_ESCAPE) { *eat = TRUE; return S_OK; }
            if (vk == VK_CONTROL || vk == VK_MENU || vk == VK_SHIFT ||
                vk == VK_LWIN || vk == VK_RWIN || (vk >= VK_LSHIFT && vk <= VK_RMENU)) {
                *eat = FALSE;
                return S_OK;
            }
            cancel();
        }
        *eat = key(ctx, vk, true) != 0;
        if (supported && manager && !editing) {
            prefs.track(vk, flags);
            if (mod && !(flags & (1L << 30)) && !composition && !engine.privateMode &&
                !restricted(ctx) && !otherModifierDown(mod)) {
                auto action = prefs.voiceAction(mod);
                if (action) {
                    *eat = FALSE;
                    waitingModifier = ctx;
                    speechOwner = GetFocus();
                    gesture.arm(mod, action == toggleVoice);
                    if (!speechOwner || (gesture.hold() && !armSpeech(VoiceGesture::holdMs))) stopVoice();
                }
            }
        }
        return S_OK;
    }
    HRESULT STDMETHODCALLTYPE OnKeyDown(ITfContext *ctx, WPARAM vk, LPARAM flags, BOOL *eat) override {
        *eat = FALSE;
        if (editing)
            return S_OK;
        if (context && context.Get() != ctx)
            cancel();
        if (speechCaret) {
            if (voice.held(unsigned(vk))) {
                if (voice.toggled() && !(flags & (1L << 30))) {
                    if (key(ctx, vk) == toggleVoice) {
                        voice.finish();
                        *eat = TRUE;
                        return S_OK;
                    }
                } else {
                    *eat = TRUE;
                    return S_OK;
                }
            }
            cancel();
            if (vk == VK_ESCAPE) { *eat = TRUE; return S_OK; }
        }
        auto code = key(ctx, vk);
        if (code == startVoice || code == toggleVoice) {
            if (flags & (1L << 30)) { *eat = TRUE; return S_OK; }
            auto result = edit(ctx, client, TF_ES_READ | TF_ES_SYNC, [this, ctx, vk, code](TfEditCookie ec) {
                return startListening(ctx, ec, unsigned(vk), code == toggleVoice);
            });
            if (FAILED(result)) cancel();
            *eat = result == S_OK;
            return S_OK;
        }
        if (!code)
            return S_OK;
        if (code == toggleMode || code == togglePrivate) {
            try {
                if (!(flags & (1L << 30))) {
                    if (code == toggleMode)
                        switchLanguage(ctx);
                    else {
                        cancel();
                        engine.privateMode = !engine.privateMode;
                        announce(true);
                    }
                }
                *eat = TRUE;
            } catch (...) {}
            return S_OK;
        }
        if (code == INK_REMOVE && (flags & (1L << 30))) {
            *eat = TRUE;
            return S_OK;
        }
        editing = true;
        // No engine mutation during OnTestKeyDown or without a TSF write lock.
        auto hr = edit(ctx, client, TF_ES_SYNC, [this, ctx, code](TfEditCookie ec) {
            return process(ctx, ec, code);
        });
        editing = false;
        *eat = hr == S_OK;
        if (FAILED(hr))
            cancel();
        return S_OK;
    }
    HRESULT STDMETHODCALLTYPE OnTestKeyUp(ITfContext *ctx, WPARAM vk, LPARAM flags, BOOL *eat) override {
        const auto mod = Preferences::modifier(vk, flags);
        const auto edge = gesture.event(mod, true);
        if (edge == VoiceGesture::Toggle) {
            auto pending = std::move(waitingModifier);
            *eat = FALSE;
            if (editing || !voiceFocused(ctx)) return S_OK;
            if (voice.toggled() && ctx == context.Get()) {
                voice.finish();
            } else if (pending.Get() == ctx && !composition && !voice.active()) {
                try {
                    prefs.refresh(chinese);
                    if (prefs.voiceAction(mod) != toggleVoice) return S_OK;
                } catch (...) { return S_OK; }
                auto hr = edit(ctx, client, TF_ES_READ | TF_ES_SYNC, [this, ctx, mod](TfEditCookie ec) {
                    return startListening(ctx, ec, mod, true);
                });
                if (hr != S_OK) stopVoice();
            }
            return S_OK;
        }
        if (edge == VoiceGesture::Release) {
            if (waitingModifier) stopVoice();
            else if (ctx == context.Get() && voiceFocused(ctx)) {
                voice.release();
            } else cancel();
            *eat = FALSE;
            return S_OK;
        }
        if (!mod && voice.held(unsigned(vk))) { *eat = TRUE; return S_OK; }
        *eat = supported && manager && !editing && prefs.released(vk, flags, false) && !restricted(ctx);
        return S_OK;
    }
    HRESULT STDMETHODCALLTYPE OnKeyUp(ITfContext *ctx, WPARAM vk, LPARAM flags, BOOL *eat) override {
        *eat = FALSE;
        if (voice.held(unsigned(vk))) {
            if (ctx == context.Get() && voiceFocused(ctx)) voice.release();
            else cancel();
            *eat = TRUE;
            return S_OK;
        }
        if (supported && manager && !editing && prefs.released(vk, flags, true) && !restricted(ctx)) {
            try {
                switchLanguage(ctx);
                *eat = TRUE;
            } catch (...) {}
        }
        return S_OK;
    }
    HRESULT STDMETHODCALLTYPE OnPreservedKey(ITfContext *, REFGUID, BOOL *eat) override {
        *eat = FALSE;
        return S_OK;
    }
    HRESULT STDMETHODCALLTYPE OnCompositionTerminated(TfEditCookie, ITfComposition *old) override {
        if (old == composition.Get())
            reset();
        return S_OK;
    }
    HRESULT STDMETHODCALLTYPE OnEndEdit(ITfContext *ctx, TfEditCookie ec, ITfEditRecord *) override {
        if (!editing && speechCaret && ctx == context.Get()) { cancel(); return S_OK; }
        if (editing || !composition || ctx != context.Get()) return S_OK;
        // This is a read-only lock. Never edit a new selection on behalf of
        // the old composition, even when the application moved the caret.
        TF_SELECTION sel{};
        ULONG n{};
        if (ctx->GetSelection(ec, TF_DEFAULT_SELECTION, 1, &sel, &n) != S_OK || !n)
            return S_OK;
        ComPtr<ITfRange> selected, range;
        selected.Attach(sel.range);
        LONG a{}, b{};
        if (selected && composition && composition->GetRange(range.GetAddressOf()) == S_OK && range &&
            selected->CompareStart(ec, range.Get(), TF_ANCHOR_START, &a) == S_OK &&
            selected->CompareEnd(ec, range.Get(), TF_ANCHOR_END, &b) == S_OK && (a < 0 || b > 0))
            cancel(TF_ES_ASYNC);
        return S_OK;
    }
    HRESULT STDMETHODCALLTYPE OnLayoutChange(ITfContext *ctx, TfLayoutCode code, ITfContextView *) override {
        if (editing || !composition || ctx != context.Get()) return S_OK;
        if (code == TF_LC_DESTROY) {
            ++revision;
            panel.hide();
            return S_OK;
        }
        auto id = revision;
        if (pendingLayout == id) return S_OK;
        pendingLayout = id;
        ComPtr<Tip> keep(this);
        auto hr = edit(ctx, client, TF_ES_READ | TF_ES_ASYNCDONTCARE, [this, keep, ctx, id](TfEditCookie ec) {
            if (pendingLayout != id) return S_FALSE;
            pendingLayout = 0;
            if (editing || revision != id || ctx != context.Get()) return S_FALSE;
            TF_SELECTION sel{};
            ULONG n{};
            if (ctx->GetSelection(ec, TF_DEFAULT_SELECTION, 1, &sel, &n) == S_OK && n && sel.range) {
                ComPtr<ITfRange> caret;
                caret.Attach(sel.range);
                if (id == revision) locate(ctx, ec, caret.Get());
            }
            return S_OK;
        });
        if (FAILED(hr) && pendingLayout == id) pendingLayout = 0;
        return S_OK;
    }
    HRESULT STDMETHODCALLTYPE OnSetThreadFocus() override { focus(true); return S_OK; }
    HRESULT STDMETHODCALLTYPE OnKillThreadFocus() override { focus(false); return S_OK; }
    HRESULT STDMETHODCALLTYPE OnSetFocus(BOOL foreground) override {
        focus(foreground != FALSE);
        return S_OK;
    }
    HRESULT STDMETHODCALLTYPE OnSetFocus(ITfDocumentMgr *next, ITfDocumentMgr *old) override {
        if (next != old) {
            focus(false);
            if (next) focus(true);
        }
        return S_OK;
    }
    HRESULT STDMETHODCALLTYPE OnPushContext(ITfContext *ctx) override {
        if (ctx != context.Get()) cancel();
        return S_OK;
    }
    HRESULT STDMETHODCALLTYPE OnPopContext(ITfContext *ctx) override {
        if (ctx == context.Get()) cancel();
        return S_OK;
    }
    HRESULT STDMETHODCALLTYPE OnInitDocumentMgr(ITfDocumentMgr *) override { return S_OK; }
    HRESULT STDMETHODCALLTYPE OnUninitDocumentMgr(ITfDocumentMgr *) override { return S_OK; }
};
}

HRESULT createTip(REFIID iid, void **out) { return makeObject<Tip>(iid, out); }
