// Exercise the packaged COM DLL against native EDIT and RichEdit controls.
// This small text store implements only the TSF calls InkFlow uses. The OS
// keyboard routing and other applications are tested separately on Windows.
#include "../tsf/com.h"
#include <algorithm>
#include <iostream>
#include <stdexcept>

namespace {
#define UNUSED(name, args) HRESULT STDMETHODCALLTYPE name args override { return E_NOTIMPL; }
#define REQUIRE(test) do { if (!(test)) throw std::runtime_error(#test); } while (false)

struct Manager final : Object<ITfThreadMgr, ITfKeystrokeMgr, ITfSource> {
    HRESULT STDMETHODCALLTYPE AdviseSink(REFIID, IUnknown *, DWORD *cookie) override {
        *cookie = 1;
        return S_OK;
    }
    HRESULT STDMETHODCALLTYPE UnadviseSink(DWORD) override { return S_OK; }
    HRESULT STDMETHODCALLTYPE AdviseKeyEventSink(TfClientId, ITfKeyEventSink *, BOOL) override { return S_OK; }
    HRESULT STDMETHODCALLTYPE UnadviseKeyEventSink(TfClientId) override { return S_OK; }
    UNUSED(Activate, (TfClientId *))
    UNUSED(Deactivate, ())
    UNUSED(CreateDocumentMgr, (ITfDocumentMgr **))
    UNUSED(EnumDocumentMgrs, (IEnumTfDocumentMgrs **))
    UNUSED(GetFocus, (ITfDocumentMgr **))
    UNUSED(SetFocus, (ITfDocumentMgr *))
    UNUSED(AssociateFocus, (HWND, ITfDocumentMgr *, ITfDocumentMgr **))
    UNUSED(IsThreadFocus, (BOOL *))
    UNUSED(GetFunctionProvider, (REFCLSID, ITfFunctionProvider **))
    UNUSED(EnumFunctionProviders, (IEnumTfFunctionProviders **))
    UNUSED(GetGlobalCompartment, (ITfCompartmentMgr **))
    UNUSED(GetForeground, (CLSID *))
    UNUSED(TestKeyDown, (WPARAM, LPARAM, BOOL *))
    UNUSED(TestKeyUp, (WPARAM, LPARAM, BOOL *))
    UNUSED(KeyDown, (WPARAM, LPARAM, BOOL *))
    UNUSED(KeyUp, (WPARAM, LPARAM, BOOL *))
    UNUSED(GetPreservedKey, (ITfContext *, const TF_PRESERVEDKEY *, GUID *))
    UNUSED(IsPreservedKey, (REFGUID, const TF_PRESERVEDKEY *, BOOL *))
    UNUSED(PreserveKey, (TfClientId, REFGUID, const TF_PRESERVEDKEY *, const WCHAR *, ULONG))
    UNUSED(UnpreserveKey, (REFGUID, const TF_PRESERVEDKEY *))
    UNUSED(SetPreservedKeyDescription, (REFGUID, const WCHAR *, ULONG))
    UNUSED(GetPreservedKeyDescription, (REFGUID, BSTR *))
    UNUSED(SimulatePreservedKey, (ITfContext *, REFGUID, BOOL *))
};

struct Range final : Object<ITfRange> {
    HWND window;
    LONG first, last;
    LONG *compositionEnd;
    Range(HWND w, LONG a, LONG b, LONG *end = nullptr)
        : window(w), first(a), last(b), compositionEnd(end) {}
    HRESULT STDMETHODCALLTYPE SetText(TfEditCookie, DWORD, const WCHAR *text, LONG n) override {
        if (!compositionEnd) return E_FAIL;
        SendMessageW(window, EM_SETSEL, first, last);
        SendMessageW(window, EM_REPLACESEL, TRUE, LPARAM(text));
        *compositionEnd = last = first + n;
        return S_OK;
    }
    HRESULT STDMETHODCALLTYPE Collapse(TfEditCookie, TfAnchor anchor) override {
        if (anchor == TF_ANCHOR_END) first = last;
        else last = first;
        return S_OK;
    }
    HRESULT STDMETHODCALLTYPE ShiftStart(TfEditCookie, LONG delta, LONG *moved, const TF_HALTCOND *) override {
        first += delta;
        *moved = delta;
        return S_OK;
    }
    HRESULT STDMETHODCALLTYPE CompareStart(TfEditCookie, ITfRange *other, TfAnchor, LONG *n) override {
        *n = first - static_cast<Range *>(other)->first;
        return S_OK;
    }
    HRESULT STDMETHODCALLTYPE CompareEnd(TfEditCookie, ITfRange *other, TfAnchor, LONG *n) override {
        *n = last - static_cast<Range *>(other)->last;
        return S_OK;
    }
    HRESULT STDMETHODCALLTYPE GetText(TfEditCookie, DWORD, WCHAR *out, ULONG limit, ULONG *n) override {
        wchar_t text[256]{};
        LONG size = GetWindowTextW(window, text, ARRAYSIZE(text));
        if (first < 0 || last < first || last > size) return E_FAIL;
        *n = std::min(ULONG(last - first), limit);
        std::copy_n(text + first, *n, out);
        return S_OK;
    }
    UNUSED(GetFormattedText, (TfEditCookie, IDataObject **))
    UNUSED(GetEmbedded, (TfEditCookie, REFGUID, REFIID, IUnknown **))
    UNUSED(InsertEmbedded, (TfEditCookie, DWORD, IDataObject *))
    UNUSED(ShiftEnd, (TfEditCookie, LONG, LONG *, const TF_HALTCOND *))
    UNUSED(ShiftStartToRange, (TfEditCookie, ITfRange *, TfAnchor))
    UNUSED(ShiftEndToRange, (TfEditCookie, ITfRange *, TfAnchor))
    UNUSED(ShiftStartRegion, (TfEditCookie, TfShiftDir, BOOL *))
    UNUSED(ShiftEndRegion, (TfEditCookie, TfShiftDir, BOOL *))
    UNUSED(IsEmpty, (TfEditCookie, BOOL *))
    UNUSED(IsEqualStart, (TfEditCookie, ITfRange *, TfAnchor, BOOL *))
    UNUSED(IsEqualEnd, (TfEditCookie, ITfRange *, TfAnchor, BOOL *))
    UNUSED(AdjustForInsert, (TfEditCookie, ULONG, BOOL *))
    UNUSED(GetGravity, (TfGravity *, TfGravity *))
    UNUSED(SetGravity, (TfEditCookie, TfGravity, TfGravity))
    UNUSED(Clone, (ITfRange **))
    UNUSED(GetContext, (ITfContext **))
};

struct Store final : Object<ITfContext, ITfContextComposition, ITfInsertAtSelection,
                            ITfComposition, ITfSource, ITfContextView> {
    HWND window{};
    LONG first{}, last{};
    bool locked{}, active{}, hidden{}, clipped{}, deferRead{};
    ComPtr<ITfEditSession> deferred;
    unsigned reads{};
    ComPtr<ITfTextEditSink> edits;
    ComPtr<ITfTextLayoutSink> layout;

    HRESULT STDMETHODCALLTYPE AdviseSink(REFIID id, IUnknown *obj, DWORD *cookie) override {
        if (id == __uuidof(ITfTextEditSink)) {
            *cookie = 1;
            return obj->QueryInterface(IID_PPV_ARGS(edits.GetAddressOf()));
        }
        if (id != __uuidof(ITfTextLayoutSink)) return E_NOINTERFACE;
        *cookie = 2;
        return obj->QueryInterface(IID_PPV_ARGS(layout.GetAddressOf()));
    }
    HRESULT STDMETHODCALLTYPE UnadviseSink(DWORD cookie) override {
        if (cookie == 1) edits.Reset();
        if (cookie == 2) layout.Reset();
        return S_OK;
    }
    HRESULT STDMETHODCALLTYPE RequestEditSession(TfClientId, ITfEditSession *edit, DWORD flags, HRESULT *hr) override {
        if (flags == TF_ES_READ && deferRead) {
            ++reads;
            deferred = edit;
            *hr = TF_S_ASYNC;
            return S_OK;
        }
        *hr = locked ? E_FAIL : edit->DoEditSession(1);
        return S_OK;
    }
    HRESULT STDMETHODCALLTYPE GetStatus(TF_STATUS *status) override { *status = {}; return S_OK; }
    Range *selection() {
        DWORD a{}, b{};
        SendMessageW(window, EM_GETSEL, WPARAM(&a), LPARAM(&b));
        return new Range(window, a, b);
    }
    HRESULT STDMETHODCALLTYPE GetSelection(TfEditCookie, ULONG, ULONG, TF_SELECTION *s, ULONG *count) override {
        *count = 1;
        s->range = selection();
        return S_OK;
    }
    HRESULT STDMETHODCALLTYPE SetSelection(TfEditCookie, ULONG, const TF_SELECTION *s) override {
        auto r = static_cast<Range *>(s->range);
        SendMessageW(window, EM_SETSEL, r->first, r->last);
        return S_OK;
    }
    HRESULT STDMETHODCALLTYPE InsertTextAtSelection(TfEditCookie, DWORD flags, const WCHAR *, LONG, ITfRange **out) override {
        if (flags != TF_IAS_QUERYONLY) return E_FAIL;
        *out = selection();
        return S_OK;
    }
    HRESULT STDMETHODCALLTYPE StartComposition(TfEditCookie, ITfRange *r, ITfCompositionSink *, ITfComposition **out) override {
        first = static_cast<Range *>(r)->first;
        last = static_cast<Range *>(r)->last;
        active = true;
        return QueryInterface(IID_PPV_ARGS(out));
    }
    HRESULT STDMETHODCALLTYPE EndComposition(TfEditCookie) override { active = false; return S_OK; }
    HRESULT STDMETHODCALLTYPE GetRange(ITfRange **out) override {
        *out = new Range(window, first, last, &last);
        return S_OK;
    }
    HRESULT STDMETHODCALLTYPE GetActiveView(ITfContextView **view) override {
        return QueryInterface(IID_PPV_ARGS(view));
    }
    HRESULT STDMETHODCALLTYPE GetWnd(HWND *out) override { *out = window; return S_OK; }
    HRESULT STDMETHODCALLTYPE GetTextExt(TfEditCookie, ITfRange *, RECT *r, BOOL *clipped) override {
        *r = hidden ? RECT{} : RECT{100,100,101,120};
        *clipped = this->clipped;
        return S_OK;
    }
    UNUSED(InWriteSession, (TfClientId, BOOL *))
    UNUSED(GetStart, (TfEditCookie, ITfRange **))
    UNUSED(GetEnd, (TfEditCookie, ITfRange **))
    UNUSED(EnumViews, (IEnumTfContextViews **))
    UNUSED(GetProperty, (REFGUID, ITfProperty **))
    UNUSED(GetAppProperty, (REFGUID, ITfReadOnlyProperty **))
    UNUSED(TrackProperties, (const GUID **, ULONG, const GUID **, ULONG, ITfReadOnlyProperty **))
    UNUSED(EnumProperties, (IEnumTfProperties **))
    UNUSED(GetDocumentMgr, (ITfDocumentMgr **))
    UNUSED(CreateRangeBackup, (TfEditCookie, ITfRange *, ITfRangeBackup **))
    UNUSED(InsertEmbeddedAtSelection, (TfEditCookie, DWORD, IDataObject *, ITfRange **))
    UNUSED(EnumCompositions, (IEnumITfCompositionView **))
    UNUSED(FindComposition, (TfEditCookie, ITfRange *, IEnumITfCompositionView **))
    UNUSED(TakeOwnership, (TfEditCookie, ITfCompositionView *, ITfCompositionSink *, ITfComposition **))
    UNUSED(ShiftStart, (TfEditCookie, ITfRange *))
    UNUSED(ShiftEnd, (TfEditCookie, ITfRange *))
    UNUSED(GetRangeFromPoint, (TfEditCookie, const POINT *, DWORD, ITfRange **))
    UNUSED(GetScreenExt, (RECT *))
};
#undef UNUSED
}

void checkEditors(IClassFactory *factory) {
    ComPtr<Manager> manager;
    manager.Attach(new Manager);
    ComPtr<ITfTextInputProcessor> tip;
    REQUIRE(factory->CreateInstance(nullptr, IID_PPV_ARGS(tip.GetAddressOf())) == S_OK);
    ComPtr<ITfKeyEventSink> keys;
    REQUIRE(tip.As(&keys) == S_OK);
    REQUIRE(tip->Activate(manager.Get(), 1) == S_OK);
    HMODULE rich = LoadLibraryExW(L"msftedit.dll", nullptr, LOAD_LIBRARY_SEARCH_SYSTEM32);
    REQUIRE(rich);
    for (auto name : {L"EDIT", L"RICHEDIT50W"}) {
        ComPtr<Store> store;
        store.Attach(new Store);
        auto &w = store->window;
        w = CreateWindowExW(0, name, L"", WS_OVERLAPPEDWINDOW|WS_VISIBLE, 80, 80, 480, 220,
                            nullptr, nullptr, GetModuleHandleW(nullptr), nullptr);
        REQUIRE(w);
        SetFocus(w);
        REQUIRE(GetFocus() == w);
        auto key = [&](WPARAM vk) {
            BOOL test{}, eaten{};
            if (keys->OnTestKeyDown(store.Get(), vk, 0, &test) != S_OK || !test) return false;
            return keys->OnKeyDown(store.Get(), vk, 0, &eaten) == S_OK && eaten;
        };
        auto text = [&]() {
            wchar_t value[64]{};
            GetWindowTextW(w, value, ARRAYSIZE(value));
            return std::wstring(value);
        };
        store->locked = true;
        REQUIRE(!key('N') && text().empty());
        store->locked = false;
        BOOL claimed = TRUE;
        SendMessageW(w, EM_SETREADONLY, TRUE, 0);
        REQUIRE(keys->OnTestKeyDown(store.Get(), 'N', 0, &claimed) == S_OK && !claimed);
        REQUIRE(!key('N') && text().empty());
        SendMessageW(w, EM_SETREADONLY, FALSE, 0);
        SendMessageW(w, EM_SETPASSWORDCHAR, '*', 0);
        REQUIRE(keys->OnTestKeyDown(store.Get(), 'N', 0, &claimed) == S_OK && !claimed);
        REQUIRE(!key('N') && text().empty());
        SendMessageW(w, EM_SETPASSWORDCHAR, 0, 0);
        SetWindowTextW(w, L"abc");
        SendMessageW(w, EM_SETSEL, 1, 2);
        for (char c : std::string("NIHAO")) REQUIRE(key(c));
        REQUIRE(store->active && store->edits && store->layout);
        REQUIRE(store->layout->OnLayoutChange(store.Get(), TF_LC_CHANGE, store.Get()) == S_OK);
        auto popup = [&]() {
            HWND h{};
            while ((h = FindWindowExW(nullptr, h, L"Static", nullptr)))
                if (GetWindow(h, GW_OWNER) == w) return true;
            return false;
        };
        auto layout = [&]() {
            REQUIRE(store->layout->OnLayoutChange(store.Get(), TF_LC_CHANGE, store.Get()) == S_OK);
        };
        REQUIRE(popup());
        store->hidden = true;
        layout();
        REQUIRE(!popup());
        store->hidden = false;
        store->clipped = true;
        layout();
        REQUIRE(!popup());
        store->clipped = false;
        layout();
        REQUIRE(popup());
        store->deferRead = true;
        for (int i = 0; i < 20; ++i) layout();
        REQUIRE(store->reads == 1 && store->deferred);
        REQUIRE(key(VK_SPACE) && text() == L"a你好c");
        REQUIRE(store->deferred->DoEditSession(1) == S_FALSE && !popup());
        store->deferred.Reset();
        store->deferRead = false;
        REQUIRE(!store->active && !store->edits && !store->layout);
        REQUIRE(key('N') && key('I'));
        SendMessageW(w, EM_SETSEL, 0, 0);
        auto edits = store->edits;
        REQUIRE(edits && edits->OnEndEdit(store.Get(), 1, nullptr) == S_OK);
        REQUIRE(!store->active && text() == L"a你好c");
        REQUIRE(key('N') && key('I'));
        keys->OnSetFocus(FALSE);
        REQUIRE(!store->active && text() == L"a你好c");
        // A paste replaced the preedit before the focus callback arrived.
        REQUIRE(key('N'));
        SendMessageW(w, EM_SETSEL, store->first, store->last);
        SendMessageW(w, EM_REPLACESEL, TRUE, LPARAM(L"Z"));
        auto pasted = text();
        keys->OnSetFocus(FALSE);
        REQUIRE(!store->active && pasted.find(L'Z') != std::wstring::npos && text() == pasted);
        DestroyWindow(w);
    }
    REQUIRE(tip->Deactivate() == S_OK);
    FreeLibrary(rich);
    std::cout << "TSF test store, EDIT and RichEdit OK\n";
}
