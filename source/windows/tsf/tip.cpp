#include "candidates.h"
#include <commctrl.h>
#include <climits>
#include "../../plugins/client.h"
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
    ComPtr<ITfUIElementMgr> ui;
    ComPtr<Candidates> candidates;
    DWORD elementId{};
    bool uiOnly{};

    bool localPanel() const {
        return candidates ? candidates->local() : !uiOnly;
    }

    void endCandidates() {
        auto old = std::move(candidates);
        if (!old) return;
        auto id = std::exchange(elementId, 0);
        auto mgr = ui;
        old->disconnect();
        if (mgr) mgr->EndUIElement(id);
    }

    void publishCandidates(ITfContext *ctx, const Frame &page) {
        if (page.words.empty()) {
            endCandidates();
            return;
        }
        auto mgr = ui;
        if (!mgr) return;
        auto current = candidates;
        if (!current) {
            auto before = revision;
            ComPtr<ITfDocumentMgr> doc;
            if (FAILED(ctx->GetDocumentMgr(doc.GetAddressOf())) || !doc ||
                before != revision || context.Get() != ctx) return;
            current.Attach(new Candidates(doc.Get()));
            current->snapshot(page);
            BOOL show = TRUE;
            DWORD id{};
            // Begin/Update may synchronously change focus or terminate composition.
            if (FAILED(mgr->BeginUIElement(current.Get(), &show, &id))) {
                current->disconnect();
                return;
            }
            if (before != revision || context.Get() != ctx || !composition || ui.Get() != mgr.Get()) {
                current->disconnect();
                mgr->EndUIElement(id);
                return;
            }
            candidates = current;
            elementId = id;
            current->bind(show, [this](bool visible) {
                ComPtr<Tip> keep(this);
                if (!visible) panel.hide();
                else if (context && !editing)
                    OnLayoutChange(context.Get(), TF_LC_CHANGE, nullptr);
            });
        } else {
            current->snapshot(page);
        }
        if (!current->local()) panel.hide();
        if (candidates.Get() == current.Get()) mgr->UpdateUIElement(elementId);
    }

    DWORD editSink = TF_INVALID_COOKIE, layoutSink = TF_INVALID_COOKIE;
    Frame lastPage;
    ULONGLONG announced{};
    status::Mode lastMode = status::Idle;

    EditTask pluginTask;
    uint64_t taskFrame{};
    HWND taskTimer{}, taskOwner{};
    ComPtr<ITfRange> taskCaret;
    ComPtr<ITfContext> waitingModifier;
    ActionGesture gesture;
    RECT taskAnchor{};

    void stopTask() {
        waitingModifier.Reset();
        gesture.reset();
        if (pluginTask.active()) pluginTask.cancel();
        taskCaret.Reset();
        if (taskTimer) panel.hide();
        if (taskTimer) {
            KillTimer(taskTimer, 1);
            RemoveWindowSubclass(taskTimer, taskEvents, 1);
            DestroyWindow(std::exchange(taskTimer, nullptr));
        }
    }

    static LRESULT CALLBACK taskEvents(HWND w, UINT msg, WPARAM key, LPARAM data,
                                        UINT_PTR, DWORD_PTR ptr) {
        if (msg != WM_TIMER || (key != 1 && key != 2))
            return DefSubclassProc(w, msg, key, data);
        ComPtr<Tip> tip(reinterpret_cast<Tip *>(ptr));
        try {
            if (key == 2) {
                KillTimer(w, 2);
                if (tip->lastPage.pending && tip->composition)
                    tip->pick(tip->revision, tip->lastPage.token, UINT_MAX);
            } else tip->pollTask();
        } catch (...) { tip->cancel(); }
        return 0;
    }

    bool taskFocused(ITfContext *ctx) {
        ComPtr<ITfDocumentMgr> doc;
        ComPtr<ITfContext> top;
        return ctx && manager && !engine.privateMode && !restricted(ctx) &&
            GetFocus() == taskOwner && manager->GetFocus(doc.GetAddressOf()) == S_OK && doc &&
            doc->GetTop(top.GetAddressOf()) == S_OK && top.Get() == ctx;
    }

    static std::string utf8Text(const std::wstring &s) {
        int n = WideCharToMultiByte(CP_UTF8, WC_ERR_INVALID_CHARS, s.data(), int(s.size()), nullptr, 0, nullptr, nullptr);
        std::string out(n, 0);
        if (n) WideCharToMultiByte(CP_UTF8, WC_ERR_INVALID_CHARS, s.data(), int(s.size()), out.data(), n, nullptr, nullptr);
        return out;
    }
    bool reviewConversion(unsigned key) {
        Frame frame;
        if (!engine.key(module, key, frame, 0, 0, prefs.application())) {
            cancel();
            return true;
        }
        if (!frame.handled) return false;
        pluginTask.converted(utf8Text(frame.commit),utf8Text(frame.display),unsigned(frame.words.size()),
                        [&](unsigned i) {return utf8Text(frame.words[i]);});
        return true;
    }
    void showTask(std::wstring text) {
        if (!pluginTask.reviewing() && text.size() > 38) {
            size_t start = text.size() - 36;
            if (IS_LOW_SURROGATE(text[start])) ++start;
            text = L"…" + text.substr(start);
        }
        Frame page;
        page.token = ++taskFrame;
        page.display = L"  " + text + L"  ";
        page.native = !pluginTask.custom();
        if (!page.native) {
            auto json = pluginTask.details();
            auto units = MultiByteToWideChar(CP_UTF8, MB_ERR_INVALID_CHARS, json.data(),
                                             int(json.size()), nullptr, 0);
            if (!units || units > 65535) { cancel(); return; }
            // Existing panel wire format, page 1 with no candidate rows.
            std::wstring packet{0, 0, 1, 0, wchar_t(units)};
            packet.resize(5 + units);
            MultiByteToWideChar(CP_UTF8, MB_ERR_INVALID_CHARS, json.data(), int(json.size()),
                                packet.data()+5, units);
            auto bytes = reinterpret_cast<const unsigned char *>(packet.data());
            page.visual.assign(bytes, bytes + packet.size()*sizeof(wchar_t));
        }
        panel.show(GetAncestor(taskOwner, GA_ROOT), taskAnchor, page, module,
            [this](uint64_t id, unsigned, std::string command) {
                if (id != taskFrame || !pluginTask.active()) return;
                if (command == "cancel:") cancel();
                else if (command == "dispatch:confirm\n") pluginTask.edit(EditTask::Accept);
            });
    }

    bool armTaskTimer(UINT delay, UINT_PTR timer = 1) {
        if (!taskTimer) {
            taskTimer = CreateWindowExW(0, L"STATIC", L"", 0, 0, 0, 0, 0, HWND_MESSAGE,
                                          nullptr, module, nullptr);
            if (!taskTimer || !SetWindowSubclass(taskTimer, taskEvents, 1, DWORD_PTR(this)))
                return false;
        }
        return SetTimer(taskTimer, timer, delay, nullptr) != 0;
    }

    static bool otherModifierDown(unsigned key) {
        for (unsigned k : {VK_LCONTROL, VK_RCONTROL, VK_LMENU, VK_RMENU, VK_LSHIFT, VK_RSHIFT, VK_LWIN, VK_RWIN})
            if (k != key && (GetKeyState(k) & 0x8000)) return true;
        return false;
    }

    HRESULT startEditTask(ITfContext *ctx, TfEditCookie ec, unsigned vk, bool toggle) {
        taskOwner = GetFocus();
        if (!taskOwner || !taskFocused(ctx)) return S_FALSE;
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
            view->GetTextExt(ec, caret.Get(), &taskAnchor, &clipped) != S_OK || clipped ||
            taskAnchor.bottom <= taskAnchor.top) {
            POINT p{};
            if (!GetCaretPos(&p) || !ClientToScreen(taskOwner, &p)) GetCursorPos(&p);
            taskAnchor = {p.x, p.y, p.x + 1, p.y + 18};
        }
        wchar_t path[4096]{};
        DWORD n = GetModuleFileNameW(module, path, ARRAYSIZE(path));
        if (!n || n >= ARRAYSIZE(path)) return E_FAIL;
        std::wstring worker(path);
        worker.resize(worker.find_last_of(L'\\') + 1);
        worker += L"InkFlow-Plugins.exe";
        if (!armTaskTimer(20) || !pluginTask.start(worker, vk, toggle,prefs.route)) {
            stopTask();
            MessageBeep(MB_ICONWARNING);
            return E_FAIL;
        }
        taskCaret = caret;
        context = ctx;
        observe();
        return S_OK;
    }

    void pollTask() {
        if (auto holdKey = gesture.hold(); waitingModifier && holdKey) {
            auto ctx = std::move(waitingModifier);
            prefs.refresh(chinese);
            if (editing || composition || !taskFocused(ctx.Get()) || prefs.pluginAction(holdKey) != startTask ||
                !(GetKeyState(holdKey) & 0x8000) || otherModifierDown(holdKey)) {
                stopTask();
                return;
            }
            auto hr = edit(ctx.Get(), client, TF_ES_READ | TF_ES_SYNC, [this, ctx, holdKey](TfEditCookie ec) {
                return startEditTask(ctx.Get(), ec, holdKey, false);
            });
            if (hr != S_OK) stopTask();
            return;
        }
        if (editing || !pluginTask.active()) return;
        auto ctx = context;
        if (!taskFocused(ctx.Get())) { cancel(); return; }
        std::string text;
        auto event = pluginTask.poll(text);
        if (event == EditTask::None) return;
        std::wstring buffer(text.size(), 0);
        int n = MultiByteToWideChar(CP_UTF8, MB_ERR_INVALID_CHARS, text.data(), int(text.size()),
                                    buffer.data(), int(buffer.size()));
        if (event == EditTask::Failed || (!text.empty() && !n)) {
            cancel();
            MessageBeep(MB_ICONWARNING);
            return;
        }
        buffer.resize(n);
        std::wstring words = std::move(buffer);
        if (event == EditTask::Preview) {
            showTask(words);
            return;
        }
        KillTimer(taskTimer, 1);
        if (words.empty()) { cancel(); return; }
        // A delayed lock may run after a focus change, cancellation or a new key.
        auto id = revision;
        ComPtr<Tip> keep(this);
        auto hr = edit(ctx.Get(), client, TF_ES_ASYNCDONTCARE,
            [this, keep, ctx, id, words = std::move(words)](TfEditCookie ec) -> HRESULT {
                if (revision != id || !taskCaret || ctx.Get() != context.Get()) return S_FALSE;
                TF_SELECTION sel{};
                ULONG found{};
                if (!taskFocused(ctx.Get()) || ctx->GetSelection(ec, TF_DEFAULT_SELECTION, 1,
                    &sel, &found) != S_OK || !found) { cancel(); return S_FALSE; }
                ComPtr<ITfRange> range;
                range.Attach(sel.range);
                LONG a{}, b{};
                if (!range || sensitive(ctx.Get(), ec, range.Get(), false) ||
                    range->CompareStart(ec, taskCaret.Get(), TF_ANCHOR_START, &a) != S_OK ||
                    range->CompareEnd(ec, taskCaret.Get(), TF_ANCHOR_END, &b) != S_OK || a || b) {
                    cancel();
                    return S_FALSE;
                }
                ComPtr<ITfInsertAtSelection> insert;
                if (FAILED(ctx.As(&insert))) { cancel(); return E_FAIL; }
                editing = true;
                auto result = insert->InsertTextAtSelection(ec, TF_IAS_NOQUERY, words.c_str(),
                                                             LONG(words.size()), nullptr);
                editing = false;
                if (result == S_OK) delivered(words);
                reset();
                return result;
            });
        if (FAILED(hr)) cancel();
    }

    void delivered(const std::wstring &value) {
        if (value.empty() || engine.privateMode) return;
        unsigned n=0;
        for (auto c:value) if (c < 0xdc00 || c > 0xdfff) ++n;
        Frame reply;
        engine.key(module,INK_PIPE_COMMITTED,reply,0,n,prefs.application());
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
            pluginTask.cancel();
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
        endCandidates();
        ComPtr<ITfSource> src;
        if (old && SUCCEEDED(old.As(&src))) {
            if (a != TF_INVALID_COOKIE) src->UnadviseSink(a);
            if (b != TF_INVALID_COOKIE) src->UnadviseSink(b);
        }
    }

    void reset() {
        stopTask();
        removal = {};
        prefs.released(0, 0, true);
        detach();
        engine.reset();
    }
    void cancel(DWORD flags = TF_ES_ASYNCDONTCARE) {
        auto old = composition;
        auto ctx = context;
        auto expected = lastPage.panelPreedit ? std::wstring{} : std::move(lastPage.display);
        reset();
        // A delayed cancellation may touch only the detached composition.
        if (old && ctx)
            edit(ctx.Get(), client, flags, [old, expected = std::move(expected)](TfEditCookie ec) {
                return discard(old.Get(), ec, expected);
            });
    }
    bool canPlay(ITfContext *ctx) {
        return !engine.privateMode && edit(ctx, client, TF_ES_READ | TF_ES_SYNC,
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
            if (!code && !mods && active && vk >= VK_F1 && vk < VK_F1 + lastPage.buttons)
                code = INK_F1 + unsigned(vk - VK_F1);
            // A passed-through key has no subsequent OnKeyDown. Send only a
            // feedback category, after checking the focused field read-only.
            if (test && !code && !(mods & 7) && textKey(vk) && canPlay(ctx))
                status::press(vk == VK_RETURN ? status::Press::Enter :
                              vk == VK_BACK || vk == VK_DELETE ? status::Press::Erase : status::Press::Text);
            // Interactive jobs require their own view. Never start an invisible
            // review or recording in a thread that only accepts TSF elements.
            return (code == startTask || code == toggleTask) && (engine.privateMode || uiOnly) ? 0 : code;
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
        if (!finish) {
            publishCandidates(ctx, page);
            if (current.Get() != composition.Get() || ctx != context.Get()) return E_FAIL;
            // A host drawing the candidates needs the reading in its own control.
            page.panelPreedit = prefs.panelPreedit && localPanel();
        }
        ComPtr<ITfRange> range;
        if (FAILED(current->GetRange(range.GetAddressOf())) || !range) return E_FAIL;

        // In panel mode the TSF range is only an anchor. Do not overwrite an
        // existing selection on a keystroke or when cancelling the reading.
        const bool overlay = !finish && page.panelPreedit;
        const bool hadInline = !lastPage.panelPreedit && !lastPage.display.empty();
        if (finish && text.empty() && !hadInline) {
            detach();
            return current->EndComposition(ec);
        }
        const auto length = overlay ? 0 : text.size();
        if ((!overlay || hadInline) &&
            (FAILED(range->SetText(ec, 0, overlay ? L"" : text.c_str(), LONG(length))) ||
             current.Get() != composition.Get())) return E_FAIL;
        if (!finish) {
            // Keep cancellation matched to what SetText just wrote, even if
            // the application subsequently refuses to move the selection.
            lastPage = std::move(page);
            lastPage.commit.clear();
        }
        if (!overlay) {
            if (FAILED(range->Collapse(ec, TF_ANCHOR_END))) return E_FAIL;
            if (caret < length) {
                LONG delta = LONG(caret) - LONG(length), moved{};
                if (FAILED(range->ShiftStart(ec, delta, &moved, nullptr)) || moved != delta ||
                    FAILED(range->Collapse(ec, TF_ANCHOR_START)))
                    return E_FAIL;
            }
            TF_SELECTION selection{range.Get(), {TF_AE_NONE, FALSE}};
            if (FAILED(ctx->SetSelection(ec, 1, &selection)) || current.Get() != composition.Get())
                return E_FAIL;
        }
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
        if (!localPanel() || (lastPage.words.empty() && !lastPage.panelPreedit)) {
            panel.hide();
            return;
        }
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
        if (viewId != revision || !localPanel()) return;
        if (pos.bottom <= pos.top) {
            panel.hide();
            return;
        }
        panel.show(window ? GetAncestor(window, GA_ROOT) : nullptr, pos, lastPage, module,
            [this, viewId](uint64_t token, unsigned row, std::string command) { pick(viewId, token, row, std::move(command)); });
    }

    void pick(uint64_t viewId, uint64_t token, unsigned row, std::string command = {}) {
        if (editing || !composition || !context || viewId != revision)
            return;
        // Clicks may run after a key, focus change or deactivation. Hold the COM
        // objects until TSF grants the write lock and recheck the focused document.
        ComPtr<Tip> keep(this);
        auto ctx = context;
        edit(ctx.Get(), client, TF_ES_ASYNCDONTCARE,
             [this, keep, ctx, viewId, token, row, command = std::move(command)](TfEditCookie ec) -> HRESULT {
            if (viewId != revision || !manager || editing || !composition ||
                (row != UINT_MAX && !localPanel()) || token != lastPage.token ||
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
                if (!command.empty())
                    result = process(ctx.Get(), ec, INK_UI, token, 0, command);
                else if (row == UINT_MAX)
                    result = process(ctx.Get(), ec, INK_POLL, token);
                else if (row == Panel::Previous || row == Panel::Next)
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
                    uint64_t token = 0, unsigned row = 0, std::string_view command = {}) {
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
        if (!engine.key(module, code, page, token, row, prefs.application(), command))
            return E_FAIL;
        if (page.pending) armTaskTimer(40, 2);
        else if (taskTimer) KillTimer(taskTimer, 2);
        if (!page.handled)
            return S_FALSE;
        page.native = prefs.native;
        if (page.display.empty() && page.commit.empty() && !composition)
            return S_OK;
        if (!page.commit.empty() || page.display.empty()) {
            auto hr = replace(ctx, ec, page.commit, unsigned(page.commit.size()) - page.trailing, true, page);
            if (FAILED(hr))
                return hr;
            if (hr==S_OK) delivered(page.commit);
        }
        if (!page.display.empty())
            return replace(ctx, ec, page.display, page.caret, false, page);
        return S_OK;
    }

  public:
    ~Tip() { endCandidates(); stopTask(); }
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
        uiOnly = (flags & TF_TMF_UIELEMENTENABLEDONLY) != 0;
        supported = !(flags & (TF_TMF_SECUREMODE | TF_TMF_IMMERSIVEMODE));
        if (supported && FAILED(mgr->QueryInterface(IID_PPV_ARGS(ui.GetAddressOf()))) && uiOnly)
            return E_NOINTERFACE;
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
            ui.Reset();
            manager.Reset();
        }
        return S_OK;
    }

    HRESULT STDMETHODCALLTYPE OnTestKeyDown(ITfContext *ctx, WPARAM vk, LPARAM flags, BOOL *eat) override {
        // TSF never calls OnKeyDown for a passed-through modifier. Arm only
        // the timer here and let the application receive both modifier edges.
        const auto mod = Preferences::modifier(vk, flags);
        const auto edge = gesture.event(mod, false);
        if (edge == ActionGesture::Repeat) { *eat = FALSE; return S_OK; }
        if (edge == ActionGesture::CancelTap) waitingModifier.Reset();
        if (edge == ActionGesture::CancelHold) {
            if (waitingModifier) stopTask();
            else if (vk != VK_ESCAPE) cancel();
        }
        if (taskCaret) {
            if (pluginTask.reviewing() && !mod) { *eat = TRUE; return S_OK; }
            if (mod && pluginTask.toggled() && pluginTask.held(mod) && !otherModifierDown(mod)) {
                gesture.arm(mod, true);
                *eat = FALSE;
                return S_OK;
            }
            if ((!mod && pluginTask.held(unsigned(vk))) || vk == VK_ESCAPE) { *eat = TRUE; return S_OK; }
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
            if (mod && !(flags & (1L << 30)) && !composition && !engine.privateMode && !uiOnly &&
                !restricted(ctx) && !otherModifierDown(mod)) {
                auto action = prefs.pluginAction(mod);
                if (action) {
                    *eat = FALSE;
                    waitingModifier = ctx;
                    taskOwner = GetFocus();
                    gesture.arm(mod, action == toggleTask);
                    if (!taskOwner || (gesture.hold() && !armTaskTimer(ActionGesture::holdMs))) stopTask();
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
        if (taskCaret) {
            if (pluginTask.reviewing()) {
                *eat = TRUE;
                if (pluginTask.converting()) {
                    if (vk == VK_BACK && reviewConversion(INK_BACK)) return S_OK;
                    if (vk == VK_RETURN && reviewConversion(INK_ENTER)) return S_OK;
                    if (vk == VK_PRIOR && reviewConversion(INK_PREV)) return S_OK;
                    if (vk == VK_NEXT && reviewConversion(INK_NEXT)) return S_OK;
                }
                switch (vk) {
                case VK_ESCAPE: cancel(); break;
                case VK_RETURN: pluginTask.edit(EditTask::Accept); break;
                case VK_BACK: pluginTask.edit(EditTask::Back); break;
                case VK_DELETE: pluginTask.edit(EditTask::Remove); break;
                case VK_LEFT: pluginTask.edit(EditTask::Left); break;
                case VK_RIGHT: pluginTask.edit(EditTask::Right); break;
                case VK_HOME: pluginTask.edit(EditTask::Home); break;
                case VK_END: pluginTask.edit(EditTask::End); break;
                default: {
                    BYTE state[256];
                    WCHAR chars[8];
                    char bytes[32];
                    if (!GetKeyboardState(state)) break;
                    int n = ToUnicode(UINT(vk), (flags >> 16) & 255, state, chars, 8, 4);
                    if (n <= 0 || chars[0] < 32) break;
                    int len = WideCharToMultiByte(CP_UTF8, WC_ERR_INVALID_CHARS, chars, n, bytes, 32, nullptr, nullptr);
                    if (len == 1 && (pluginTask.converting() || (chinese && bytes[0] >= 'a' && bytes[0] <= 'z'))
                        && reviewConversion(unsigned(bytes[0]))) return S_OK;
                    if (len > 0) pluginTask.edit(EditTask::Letter, std::string(bytes, len));
                }
                }
                return S_OK;
            }
            if (pluginTask.held(unsigned(vk))) {
                if (pluginTask.toggled() && !(flags & (1L << 30))) {
                    if (key(ctx, vk) == toggleTask && pluginTask.matchesRoute(prefs.route)) {
                        pluginTask.finish();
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
        if (code == startTask || code == toggleTask) {
            if (flags & (1L << 30)) { *eat = TRUE; return S_OK; }
            auto result = edit(ctx, client, TF_ES_READ | TF_ES_SYNC, [this, ctx, vk, code](TfEditCookie ec) {
                return startEditTask(ctx, ec, unsigned(vk), code == toggleTask);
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
        if (edge == ActionGesture::Toggle) {
            auto pending = std::move(waitingModifier);
            *eat = FALSE;
            if (editing || !taskFocused(ctx)) return S_OK;
            if (pluginTask.toggled() && pluginTask.held(mod) && ctx == context.Get()) {
                pluginTask.finish();
            } else if (pending.Get() == ctx && !composition && !pluginTask.active()) {
                try {
                    prefs.refresh(chinese);
                    if (prefs.pluginAction(mod) != toggleTask) return S_OK;
                } catch (...) { return S_OK; }
                auto hr = edit(ctx, client, TF_ES_READ | TF_ES_SYNC, [this, ctx, mod](TfEditCookie ec) {
                    return startEditTask(ctx, ec, mod, true);
                });
                if (hr != S_OK) stopTask();
            }
            return S_OK;
        }
        if (edge == ActionGesture::Release) {
            if (waitingModifier) stopTask();
            else if (ctx == context.Get() && taskFocused(ctx)) {
                pluginTask.release();
            } else cancel();
            *eat = FALSE;
            return S_OK;
        }
        if (!mod && pluginTask.held(unsigned(vk))) { *eat = TRUE; return S_OK; }
        *eat = supported && manager && !editing && prefs.released(vk, flags, false) && !restricted(ctx);
        return S_OK;
    }
    HRESULT STDMETHODCALLTYPE OnKeyUp(ITfContext *ctx, WPARAM vk, LPARAM flags, BOOL *eat) override {
        *eat = FALSE;
        if (pluginTask.held(unsigned(vk))) {
            if (ctx == context.Get() && taskFocused(ctx)) pluginTask.release();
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
        if (!editing && taskCaret && ctx == context.Get()) { cancel(); return S_OK; }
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
            endCandidates();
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
                if (id == revision && !candidates && !lastPage.words.empty())
                    publishCandidates(ctx, lastPage);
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
