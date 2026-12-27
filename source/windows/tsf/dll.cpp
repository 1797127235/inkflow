#include "com.h"
#include <cwchar>

namespace {
class Factory final : public Object<IClassFactory> {
    HRESULT STDMETHODCALLTYPE CreateInstance(IUnknown *outer, REFIID iid, void **out) override {
        return outer ? CLASS_E_NOAGGREGATION : createTip(iid, out);
    }
    HRESULT STDMETHODCALLTYPE LockServer(BOOL lock) override {
        objects += lock ? 1 : -1;
        return S_OK;
    }
};

constexpr wchar_t name[] = L"InkFlow";
constexpr LANGID language = 0x0804;
constexpr wchar_t regPath[] = L"SOFTWARE\\Classes\\CLSID\\{C7A8AEF9-02D6-48DC-B361-3E5467784F14}";

HRESULT registerCom(const wchar_t *file) {
    HKEY key{};
    auto rc = RegCreateKeyExW(HKEY_LOCAL_MACHINE, regPath, 0, nullptr, 0,
                              KEY_WRITE, nullptr, &key, nullptr);
    if (rc != ERROR_SUCCESS)
        return HRESULT_FROM_WIN32(rc);
    rc = RegSetValueExW(key, nullptr, 0, REG_SZ, reinterpret_cast<const BYTE *>(name), sizeof(name));
    if (!rc)
        rc = RegSetKeyValueW(key, L"InprocServer32", nullptr, REG_SZ, file,
                             DWORD((wcslen(file) + 1) * sizeof(wchar_t)));
    if (!rc)
        rc = RegSetKeyValueW(key, L"InprocServer32", L"ThreadingModel", REG_SZ,
                             L"Apartment", sizeof(L"Apartment"));
    RegCloseKey(key);
    return HRESULT_FROM_WIN32(rc);
}

HRESULT registerProfile(ITfInputProcessorProfiles *profiles, const wchar_t *file, ULONG len) {
    ComPtr<ITfInputProcessorProfileMgr> mgr;
    auto hr = profiles->QueryInterface(IID_PPV_ARGS(mgr.GetAddressOf()));
    if (SUCCEEDED(hr))
        hr = mgr->RegisterProfile(tipId, language, profileId, name, ARRAYSIZE(name) - 1,
                                  file, len, 0, nullptr, 0, TRUE, 0);
    // Some TSF implementations expose the manager but lack the combined operation.
    if (hr != E_NOINTERFACE && hr != E_NOTIMPL)
        return hr;
    hr = profiles->Register(tipId);
    if (FAILED(hr))
        return hr;
    hr = profiles->AddLanguageProfile(tipId, language, profileId, name, ARRAYSIZE(name) - 1,
                                      file, len, 0);
    // AddLanguageProfile alone can leave a registered but disabled profile
    // on the legacy API. Match RegisterProfile(..., TRUE, ...) without
    // activating the composition service or replacing the default IME.
    if (SUCCEEDED(hr))
        hr = profiles->EnableLanguageProfile(tipId, language, profileId, TRUE);
    if (FAILED(hr))
        profiles->Unregister(tipId);
    return hr;
}

HRESULT change(bool install) {
    ComPtr<ITfInputProcessorProfiles> profiles;
    ComPtr<ITfCategoryMgr> categories;
    auto hr = CoCreateInstance(CLSID_TF_InputProcessorProfiles, nullptr, CLSCTX_INPROC_SERVER,
                               IID_PPV_ARGS(profiles.GetAddressOf()));
    if (FAILED(hr))
        return hr;
    hr = CoCreateInstance(CLSID_TF_CategoryMgr, nullptr, CLSCTX_INPROC_SERVER,
                          IID_PPV_ARGS(categories.GetAddressOf()));
    if (FAILED(hr))
        return hr;
    if (!install) {
        auto category = categories->UnregisterCategory(tipId, GUID_TFCAT_TIP_KEYBOARD, tipId);
        auto profile = profiles->Unregister(tipId);
        auto rc = RegDeleteTreeW(HKEY_LOCAL_MACHINE, regPath);
        if (rc && rc != ERROR_FILE_NOT_FOUND)
            return HRESULT_FROM_WIN32(rc);
        return FAILED(profile) ? profile : category;
    }
    wchar_t file[1024];
    auto len = GetModuleFileNameW(module, file, ARRAYSIZE(file));
    if (!len || len == ARRAYSIZE(file))
        return E_FAIL;
    hr = registerCom(file);
    if (SUCCEEDED(hr))
        hr = registerProfile(profiles.Get(), file, len);
    if (SUCCEEDED(hr)) {
        hr = categories->RegisterCategory(tipId, GUID_TFCAT_TIP_KEYBOARD, tipId);
        if (FAILED(hr))
            profiles->Unregister(tipId);
    }
    if (FAILED(hr))
        RegDeleteTreeW(HKEY_LOCAL_MACHINE, regPath);
    return hr;
}

HRESULT registration(bool install) {
    auto init = CoInitializeEx(nullptr, COINIT_APARTMENTTHREADED);
    if (FAILED(init) && init != RPC_E_CHANGED_MODE)
        return init;
    auto result = change(install);
    if (SUCCEEDED(init))
        CoUninitialize();
    return result;
}
}

BOOL WINAPI DllMain(HINSTANCE h, DWORD reason, LPVOID) {
    if (reason == DLL_PROCESS_ATTACH)
        module = h;
    return TRUE;
}
extern "C" HRESULT WINAPI DllGetClassObject(REFCLSID id, REFIID iid, void **out) {
    return id == tipId ? makeObject<Factory>(iid, out) : CLASS_E_CLASSNOTAVAILABLE;
}
extern "C" HRESULT WINAPI DllCanUnloadNow() { return objects == 0 ? S_OK : S_FALSE; }
extern "C" HRESULT WINAPI DllRegisterServer() { return registration(true); }
extern "C" HRESULT WINAPI DllUnregisterServer() { return registration(false); }
