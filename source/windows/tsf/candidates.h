#pragma once
#include "com.h"
#include "../ipc/client.h"
#include <functional>

// The bundled MinGW headers declare ITfUIElementMgr but omit its candidate interface.
#ifndef __ITfCandidateListUIElement_INTERFACE_DEFINED__
struct ITfCandidateListUIElement : ITfUIElement {
    virtual HRESULT STDMETHODCALLTYPE GetUpdatedFlags(DWORD *) = 0;
    virtual HRESULT STDMETHODCALLTYPE GetDocumentMgr(ITfDocumentMgr **) = 0;
    virtual HRESULT STDMETHODCALLTYPE GetCount(UINT *) = 0;
    virtual HRESULT STDMETHODCALLTYPE GetSelection(UINT *) = 0;
    virtual HRESULT STDMETHODCALLTYPE GetString(UINT, BSTR *) = 0;
    virtual HRESULT STDMETHODCALLTYPE GetPageIndex(UINT *, UINT, UINT *) = 0;
    virtual HRESULT STDMETHODCALLTYPE SetPageIndex(UINT *, UINT) = 0;
    virtual HRESULT STDMETHODCALLTYPE GetCurrentPage(UINT *) = 0;
};
__CRT_UUID_DECL(ITfCandidateListUIElement,0xea1ea138,0x19df,0x11d7,0xa6,0xd2,0x00,0x06,0x5b,0x84,0x43,0x5c)
#endif

// Rime owns paging. Expose the visible page as one list, with the exact row
// numbers used by the existing keyboard and pointer paths. Never query the
// engine from a TSF callback: an application may read during BeginUIElement.
class Candidates final : public Object<ITfCandidateListUIElement> {
    ComPtr<ITfDocumentMgr> document;
    std::vector<std::wstring> words;
    UINT selected{};
    BOOL visible = FALSE;
    std::function<void(bool)> onShow;
  public:
    explicit Candidates(ITfDocumentMgr *doc) : document(doc) {}
    void snapshot(const Frame &page) {
        words = page.words;
        selected = page.selected;
    }
    void bind(BOOL show, std::function<void(bool)> callback) {
        visible = show;
        onShow = std::move(callback);
    }
    void disconnect() {
        onShow = {};
        visible = FALSE;
        words.clear();
        selected = 0;
        document.Reset();
    }
    bool local() const { return visible != FALSE; }
    HRESULT STDMETHODCALLTYPE QueryInterface(REFIID iid, void **out) override {
        return Object::QueryInterface(iid == __uuidof(ITfUIElement)
            ? __uuidof(ITfCandidateListUIElement) : iid, out);
    }
    HRESULT STDMETHODCALLTYPE GetDescription(BSTR *out) override {
        if (!out) return E_POINTER;
        *out = SysAllocString(L"InkFlow");
        return *out ? S_OK : E_OUTOFMEMORY;
    }
    HRESULT STDMETHODCALLTYPE GetGUID(GUID *out) override {
        if (!out) return E_POINTER;
        *out = {0x942f50a4,0x8cfd,0x43ec,{0xaa,0x20,0x9c,0x6e,0xf6,0xc0,0x60,0x20}};
        return S_OK;
    }
    HRESULT STDMETHODCALLTYPE Show(BOOL show) override {
        if (!onShow) return S_FALSE;
        if (local() == (show != FALSE)) return S_OK;
        visible = show;
        try {
            auto notify = onShow;
            notify(local());
            return S_OK;
        } catch (...) { return E_FAIL; }
    }
    HRESULT STDMETHODCALLTYPE IsShown(BOOL *out) override {
        if (!out) return E_POINTER;
        *out = visible;
        return S_OK;
    }
    HRESULT STDMETHODCALLTYPE GetUpdatedFlags(DWORD *out) override {
        if (!out) return E_POINTER;
        *out = 0x3f; // All six TF_CLUIE fields are supplied with each snapshot.
        return S_OK;
    }
    HRESULT STDMETHODCALLTYPE GetDocumentMgr(ITfDocumentMgr **out) override {
        if (!out) return E_POINTER;
        *out = nullptr;
        return document ? document.CopyTo(out) : E_UNEXPECTED;
    }
    HRESULT STDMETHODCALLTYPE GetCount(UINT *out) override {
        if (!out) return E_POINTER;
        *out = UINT(words.size());
        return S_OK;
    }
    HRESULT STDMETHODCALLTYPE GetSelection(UINT *out) override {
        if (!out) return E_POINTER;
        *out = selected;
        return words.empty() ? S_FALSE : S_OK;
    }
    HRESULT STDMETHODCALLTYPE GetString(UINT index, BSTR *out) override {
        if (!out) return E_POINTER;
        *out = nullptr;
        if (index >= words.size()) return E_INVALIDARG;
        const auto &s = words[index];
        *out = SysAllocStringLen(s.data(), UINT(s.size()));
        return *out ? S_OK : E_OUTOFMEMORY;
    }
    HRESULT STDMETHODCALLTYPE GetPageIndex(UINT *starts, UINT capacity, UINT *count) override {
        if (!count || (capacity && !starts)) return E_POINTER;
        *count = words.empty() ? 0 : 1;
        if (capacity && *count) starts[0] = 0;
        return S_OK;
    }
    HRESULT STDMETHODCALLTYPE SetPageIndex(UINT *starts, UINT count) override {
        if (count && !starts) return E_POINTER;
        return count == 1 && starts[0] == 0 ? S_OK : E_NOTIMPL;
    }
    HRESULT STDMETHODCALLTYPE GetCurrentPage(UINT *out) override {
        if (!out) return E_POINTER;
        *out = 0;
        return words.empty() ? S_FALSE : S_OK;
    }
};
