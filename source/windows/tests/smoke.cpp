#include "../ipc/client.h"
#include "../ipc/status.h"
#include "../ipc/reply.h"
#include "../tsf/preferences.h"
#include "../tsf/com.h"
#include "../panel/panel.h"
#include <algorithm>
#include <bit>
#include <chrono>
#include <iostream>
#include <stdexcept>

static Frame press(Client &client, unsigned key) {
    Frame f;
    if (!client.key(nullptr, key, f) || !f.handled)
        throw std::runtime_error("request failed at key " + std::to_string(key));
    return f;
}
static Frame type(Client &client, const char *keys) {
    Frame f;
    while (*keys)
        f = press(client, *keys++);
    return f;
}
#define CHECK(x) do { if (!(x)) throw std::runtime_error(#x); } while (false)
void checkEditors(IClassFactory *factory);

static void checkReplies() {
    auto test = [](uint32_t size, unsigned chunk, int delta, bool valid) {
        std::vector<unsigned char> message(size + 8 + delta, 0x42);
        std::memcpy(message.data(), valid ? "IF03" : "IF00", 4);
        std::memcpy(message.data() + 4, &size, 4);
        size_t offset{};
        auto read = [&](unsigned char *dst, uint32_t capacity) {
            auto count = std::min<size_t>({chunk, capacity, message.size() - offset});
            std::memcpy(dst, message.data() + offset, count);
            offset += count;
            return uint32_t(count);
        };
        return inkflow::readReply(read, [&](const unsigned char *body, uint32_t n) {
            return n == size && std::all_of(body, body + n, [](auto b) { return b == 0x42; });
        });
    };
    for (unsigned n : {0, 1, 1024, 1025, 32760})
        for (unsigned chunk : {1, 5, 8, 17, 32768})
            CHECK(test(n, chunk, 0, true));
    CHECK(!test(100, 5, -1, true));
    CHECK(!test(1, 8, -1, true));
    CHECK(!test(32761, 32768, 0, true));
    CHECK(!test(100, 10, 0, false));
}

static void checkRegistration() {
    // Inspect the current user without enabling a profile or changing the
    // foreground input method. Run from the installed directory.
    ComPtr<ITfTextInputProcessor> tip;
    CHECK(CoCreateInstance(tipId, nullptr, CLSCTX_INPROC_SERVER, IID_PPV_ARGS(tip.GetAddressOf())) == S_OK);
    ComPtr<ITfInputProcessorProfiles> profiles;
    CHECK(CoCreateInstance(CLSID_TF_InputProcessorProfiles, nullptr, CLSCTX_INPROC_SERVER,
                           IID_PPV_ARGS(profiles.GetAddressOf())) == S_OK);
    BOOL enabled{};
    CHECK(profiles->IsEnabledLanguageProfile(tipId, 0x0804, profileId, &enabled) == S_OK && enabled);
    std::cout << "Registered COM class and enabled zh-CN profile OK\n";
}

static void checkDll(bool editors) {
    auto dll = LoadLibraryExW(L"InkFlow-TIP.dll", nullptr,
                              LOAD_LIBRARY_SEARCH_APPLICATION_DIR | LOAD_LIBRARY_SEARCH_SYSTEM32);
    CHECK(dll);
    using Factory = HRESULT (WINAPI *)(REFCLSID, REFIID, void **);
    using Unload = HRESULT (WINAPI *)();
    auto get = std::bit_cast<Factory>(GetProcAddress(dll, "DllGetClassObject"));
    auto unload = std::bit_cast<Unload>(GetProcAddress(dll, "DllCanUnloadNow"));
    CHECK(get && unload && unload() == S_OK);
    CHECK(GetProcAddress(dll, "DllRegisterServer") && GetProcAddress(dll, "DllUnregisterServer"));
    {
        ComPtr<IClassFactory> factory;
        CHECK(get(tipId, IID_PPV_ARGS(factory.GetAddressOf())) == S_OK);
        if (editors) checkEditors(factory.Get());
        ComPtr<ITfTextInputProcessor> tip;
        CHECK(factory->CreateInstance(nullptr, IID_PPV_ARGS(tip.GetAddressOf())) == S_OK);
        ComPtr<ITfKeyEventSink> sink;
        CHECK(tip.As(&sink) == S_OK && unload() == S_FALSE);
        ComPtr<ITfTextEditSink> edit;
        ComPtr<ITfTextLayoutSink> layout;
        CHECK(tip.As(&edit) == S_OK && tip.As(&layout) == S_OK);
        BOOL eaten = TRUE;
        CHECK(sink->OnTestKeyDown(nullptr, 'N', 0, &eaten) == S_OK && !eaten);
    }
    CHECK(unload() == S_OK);
    FreeLibrary(dll);
}

static void pump() {
    MSG msg{};
    while (PeekMessageW(&msg, nullptr, 0, 0, PM_REMOVE)) {
        TranslateMessage(&msg);
        DispatchMessageW(&msg);
    }
    Sleep(2);
}

static HWND findPopup(HWND parent, bool layered) {
    HWND popup = nullptr;
    while ((popup = FindWindowExW(nullptr, popup, L"Static", nullptr))) {
        if (GetWindow(popup, GW_OWNER) == parent && IsWindowVisible(popup) &&
            bool(GetWindowLongPtrW(popup, GWL_EXSTYLE) & WS_EX_LAYERED) == layered)
            return popup;
    }
    return nullptr;
}

static void checkTray() {
    HWND tray = FindWindowW(status::trayClass, nullptr);
    CHECK(tray);
    HWND edit = CreateWindowExW(0, L"EDIT", L"InkFlow", WS_OVERLAPPEDWINDOW | WS_VISIBLE,
                                80, 80, 480, 220, nullptr, nullptr, GetModuleHandleW(nullptr), nullptr);
    CHECK(edit);
    SetForegroundWindow(edit);
    SetFocus(edit);
    auto deadline = GetTickCount64() + 2000;
    while (GetForegroundWindow() != edit && GetTickCount64() < deadline) pump();
    CHECK(GetForegroundWindow() == edit);
    status::publish(status::PrivateChinese, true);
    HWND badge{};
    while (!(badge = findPopup(tray, true)) && GetTickCount64() < deadline) pump();
    CHECK(badge && GetFocus() == edit);
    wchar_t label[64]{};
    GetWindowTextW(badge, label, ARRAYSIZE(label));
    const auto language = Preferences().uiLanguage();
    const auto expected = language == "zh-CN" ? L"中文 · 无痕" :
                          language == "zh-TW" ? L"中文 · 無痕" : L"Chinese · Private";
    CHECK(!wcscmp(label, expected));
    deadline = GetTickCount64() + 2500;
    while (IsWindowVisible(badge) && GetTickCount64() < deadline) pump();
    CHECK(!IsWindowVisible(badge) && GetForegroundWindow() == edit);
    status::publish(status::Idle);
    DestroyWindow(edit);
    std::cout << "Tray status, focus and dismissal OK\n";
}

static void checkWindow(Client &client, Frame frame) {
    frame.hasNext = true;
    HWND parent = CreateWindowExW(0, L"EDIT", L"", WS_OVERLAPPEDWINDOW, 80, 80, 480, 220,
                                  nullptr, nullptr, GetModuleHandleW(nullptr), nullptr);
    CHECK(parent);
    ShowWindow(parent, SW_SHOW);
    SetFocus(parent);
    Panel panel;
    uint64_t clicked = 0;
    unsigned row = 0;
    panel.show(parent, {100,100,101,122}, frame, nullptr, [&](uint64_t token, unsigned i) {
        clicked = token;
        row = i;
    });
    auto deadline = GetTickCount64() + 6000;
    while (!findPopup(parent, true) && GetTickCount64() < deadline)
        pump();
    HWND popup = findPopup(parent, true);
    CHECK(popup && !findPopup(parent, false));
    CHECK(GetFocus() == parent);
    CHECK(SendMessageW(popup, WM_MOUSEACTIVATE, 0, 0) == MA_NOACTIVATE);
    RECT rect{};
    CHECK(GetWindowRect(popup, &rect));
    // Reuse the same token, as when an editor scrolls without a keystroke.
    auto top = rect.top;
    panel.show(parent, {100,155,101,177}, frame, nullptr, [&](uint64_t token, unsigned i) {
        clicked = token;
        row = i;
    });
    deadline = GetTickCount64() + 3000;
    while (GetWindowRect(popup, &rect) && rect.top == top && GetTickCount64() < deadline)
        pump();
    CHECK(rect.top == top + 55 && GetFocus() == parent);
    auto hit = [&](int x, int y) {
        return SendMessageW(popup, WM_NCHITTEST, 0, MAKELPARAM(rect.left+x,rect.top+y));
    };
    CHECK(hit(0,0) == HTTRANSPARENT);
    // The default theme has a single horizontal row.
    int x = 0, y = (rect.bottom-rect.top)/2;
    while (x < rect.right - rect.left && hit(x,y) != HTCLIENT)
        ++x;
    CHECK(x < rect.right - rect.left);
    auto wheel = [&](int delta) {
        SendMessageW(popup, WM_MOUSEWHEEL, MAKEWPARAM(0, delta), MAKELPARAM(rect.left+x,rect.top+y));
    };
    wheel(WHEEL_DELTA);
    wheel(-WHEEL_DELTA/2);
    CHECK(!clicked);
    wheel(-WHEEL_DELTA/2);
    CHECK(clicked == frame.token && row == Panel::Next && GetFocus() == parent);
    clicked = 0;
    int next = rect.right - rect.left - MulDiv(16, GetDpiForWindow(parent), 96);
    SendMessageW(popup, WM_LBUTTONDOWN, MK_LBUTTON, MAKELPARAM(next,y));
    SendMessageW(popup, WM_LBUTTONUP, 0, MAKELPARAM(next,y));
    CHECK(clicked == frame.token && row == Panel::Next && GetFocus() == parent);
    clicked = 0;
    SendMessageW(popup, WM_LBUTTONDOWN, MK_LBUTTON, MAKELPARAM(x,y));
    SendMessageW(popup, WM_LBUTTONUP, 0, MAKELPARAM(x,y));
    CHECK(clicked == frame.token && row == 0 && GetFocus() == parent);
    Frame picked;
    CHECK(client.key(nullptr, INK_PICK, picked, clicked, row) && picked.commit == L"你好");
    if (GetEnvironmentVariableW(L"INKFLOW_TEST_PREVIEW", nullptr, 0)) {
        deadline = GetTickCount64() + 12000;
        while (GetTickCount64() < deadline)
            pump();
    }
    panel.hide();
    CHECK(!IsWindow(popup));
    // Successful commit removes all clickable rows before playing feedback.
    Frame mascot = frame;
    mascot.theme = "whale";
    panel.show(parent, {100,100,101,122}, mascot);
    deadline = GetTickCount64() + 6000;
    while (!findPopup(parent, true) && GetTickCount64() < deadline) pump();
    popup = findPopup(parent, true);
    CHECK(popup && GetWindowRect(popup, &rect));
    panel.commit();
    CHECK(IsWindowVisible(popup) && GetWindowRect(popup, &rect));
    CHECK(rect.right - rect.left == rect.bottom - rect.top);
    CHECK(hit(15,15) == HTTRANSPARENT && GetFocus() == parent);
    deadline = GetTickCount64() + 1800;
    while (IsWindow(popup) && GetTickCount64() < deadline) pump();
    CHECK(!IsWindow(popup));
    Frame invalid = frame;
    invalid.visual.clear();
    panel.show(parent, {100,100,101,122}, invalid);
    popup = findPopup(parent, false);
    CHECK(popup && GetFocus() == parent);
    wchar_t text[256]{};
    GetWindowTextW(popup, text, ARRAYSIZE(text));
    CHECK(std::wstring(text).find(L"你好") != std::wstring::npos);
    panel.hide();
    CHECK(!IsWindow(popup));
    DestroyWindow(parent);
}

static void checkPreferences() {
    Preferences prefs;
    bool chinese = false;
    prefs.refresh(chinese);
    CHECK(chinese && !prefs.native && prefs.scene == "办公" && prefs.theme == "moonrise");
    CHECK(prefs.key(VK_F8, false, true, 1, false) == toggleMode);
    CHECK(!prefs.key(VK_SPACE, false, true, 1, false));
    CHECK(prefs.key(VK_NEXT, true, true, 0, false) == INK_NEXT);
    Client a;
    a.scene = prefs.scene;
    auto custom = type(a, "nihao");
    custom.theme = prefs.theme;
    checkWindow(a, custom);
    CHECK(type(a, "ni").words.size() == 7);
    press(a, INK_ESC);
    a.paired = true;
    auto pair = press(a, '(');
    CHECK(pair.commit == L"（）" && pair.trailing == 1);
    auto page = type(a, "weeknote");
    CHECK(!page.words.empty() && page.words.front() == L"本周总结");
    press(a, INK_ESC);
    a.privateMode = true;
    page = type(a, "weeknote");
    for (const auto &word : page.words)
        CHECK(word != L"本周总结");
    std::cout << "Live Windows preferences, scene, shortcuts, phrases and private mode OK\n";
}

// Measure only the synchronous key path through the real host. No clipboard,
// simulated system keystrokes, rendering or user dictionary updates.
static void benchmark() {
    using Clock = std::chrono::steady_clock;
    Client client;
    client.privateMode = true;
    std::vector<long long> samples;
    samples.reserve(1200);
    for (int cycle = -10; cycle < 200; ++cycle) {
        Frame result;
        for (unsigned char key : std::string("nihao ")) {
            auto start = Clock::now();
            result = press(client, key);
            auto elapsed = Clock::now() - start;
            if (cycle >= 0)
                samples.push_back(std::chrono::duration_cast<std::chrono::microseconds>(elapsed).count());
        }
        CHECK(result.commit == L"你好");
    }
    std::sort(samples.begin(), samples.end());
    auto percentile = [&](unsigned p) { return samples[(samples.size() * p + 99) / 100 - 1]; };
    std::cout << R"({"samples":)" << samples.size() << R"(,"p50_us":)" << percentile(50)
              << R"(,"p95_us":)" << percentile(95) << R"(,"p99_us":)" << percentile(99)
              << R"(,"max_us":)" << samples.back() << "}\n";
}

int main(int argc, char **argv) try {
    if (argc == 2 && std::string(argv[1]) == "--idle") {
        Client idle, composing;
        composing.privateMode = idle.privateMode = true;
        CHECK(type(idle, "nihao ").commit == L"你好");
        auto page = type(composing, "nihao");
        Sleep(31500);
        Frame picked;
        CHECK(composing.key(nullptr, INK_PICK, picked, page.token, 0) && picked.commit == L"你好");
        CHECK(type(idle, "zhongguo ").commit == L"中国");
        std::cout << "Idle session resume and preserved composition OK\n";
        return 0;
    }
    if (argc == 2 && std::string(argv[1]) == "--registration") {
        CHECK(SUCCEEDED(CoInitializeEx(nullptr, COINIT_APARTMENTTHREADED)));
        checkRegistration();
        CoUninitialize();
        return 0;
    }
    if (argc == 2 && std::string(argv[1]) == "--benchmark") {
        benchmark();
        return 0;
    }
    if (argc == 2 && std::string(argv[1]) == "--traditional") {
        Client client;
        auto page = type(client, "zhongguo");
        CHECK(!page.words.empty() && page.words.front() == L"中國");
        CHECK(press(client, '1').commit == L"中國");
        CHECK(type(client, "shurufa ").commit == L"輸入法");
        CHECK(type(client, "inkflow ").commit == L"InkFlow");
        std::cout << "Traditional candidates and commit OK\n";
        return 0;
    }
    if (argc == 2 && std::string(argv[1]) == "--preferences") {
        checkPreferences();
        return 0;
    }
    checkReplies();
    checkDll(argc == 2 && std::string(argv[1]) == "--tray");
    if (argc == 2 && std::string(argv[1]) == "--tray") checkTray();
    CHECK(textKey('A') && textKey('3') && textKey(VK_BACK) && textKey(VK_SPACE));
    CHECK(textKey(VK_OEM_PERIOD) && textKey(VK_NUMPAD0) && textKey(VK_RETURN));
    CHECK(!textKey(VK_CONTROL) && !textKey(VK_LEFT) && !textKey(VK_F1));
    CHECK(translate('A', false, true, false, false, false, false, false) == 'a');
    CHECK(!translate('A', false, false, false, false, false, false, false));
    CHECK(!translate('C', true, true, true, false, false, false, false));
    CHECK(!translate(VK_SPACE, false, true, false, false, false, false, false));
    CHECK(translate(VK_SPACE, true, true, true, false, false, false, false) == toggleMode);
    Client a, b;
    Client tray;
    Frame ack;
    CHECK(tray.key(nullptr, textPress, ack) && ack.commit.empty() && ack.words.empty());
    CHECK(tray.key(nullptr, deletePress, ack) && ack.commit.empty() && ack.words.empty());
    CHECK(tray.key(nullptr, enterPress, ack) && ack.commit.empty() && ack.words.empty());
    CHECK(tray.key(nullptr, modeZh, ack) && ack.commit.empty() && ack.words.empty());
    CHECK(tray.key(nullptr, modeEn, ack) && ack.commit.empty() && ack.words.empty());
    auto page = type(a, "nihao");
    CHECK(!page.words.empty() && page.words.front() == L"你好");
    checkWindow(a, page);
    auto before = type(a, "ni");
    type(a, "hao");
    Frame stale;
    CHECK(a.key(nullptr, INK_PICK, stale, before.token, 0) && !stale.handled);
    type(b, "zhongguo");
    CHECK(press(a, ' ').commit == L"你好");
    CHECK(press(b, '1').commit == L"中国");
    type(a, "niho");
    press(a, INK_LEFT);
    CHECK(type(a, "a ").commit == L"你好");
    type(a, "nihaoo");
    press(a, INK_BACK);
    CHECK(press(a, INK_ENTER).commit == L"nihao");
    type(a, "ni");
    CHECK(press(a, INK_COMMIT_RAW).commit == L"ni");
    page = type(b, "ni");
    CHECK(!page.hasPrev && page.hasNext);
    Frame turned;
    CHECK(b.key(nullptr, INK_NEXT, turned, page.token) && turned.handled);
    CHECK(turned.hasPrev && turned.words != page.words);
    CHECK(b.key(nullptr, INK_NEXT, stale, page.token) && !stale.handled);
    CHECK(press(b, INK_PREV).words == page.words);
    CHECK(press(b, INK_DOWN).selected == 1);
    CHECK(press(b, ' ').commit == page.words.at(1));
    type(a, "ni");
    auto esc = press(a, INK_ESC);
    CHECK(esc.display.empty() && esc.commit.empty());
    type(a, "zhong");
    a.reset();
    CHECK(type(a, "nihao1").commit == L"你好");
    std::cout << "Windows COM, panel, IPC and engine replay OK\n";
    return 0;
} catch (const std::exception &e) {
    std::cerr << e.what() << " (" << GetLastError() << ")\n";
    return 1;
}
