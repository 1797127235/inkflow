#include "panel.h"
#include <commctrl.h>
#include <windowsx.h>
#include <algorithm>
#include <cstring>

namespace {
// Render transparent pixels at the DPI of the editor, without changing its
// process-wide awareness. Interpolate premultiplied components, including alpha.
bool upload(HWND hwnd, POINT at, SIZE size, const unsigned char *pixels, int w, int h) {
    BITMAPINFO info{};
    auto &header = info.bmiHeader;
    header.biSize = sizeof(header);
    header.biWidth = size.cx;
    header.biHeight = -size.cy;
    header.biPlanes = 1;
    header.biBitCount = 32;
    header.biCompression = BI_RGB;
    auto dc = CreateCompatibleDC(nullptr);
    if (!dc)
        return false;
    void *bits{};
    auto image = CreateDIBSection(dc, &info, DIB_RGB_COLORS, &bits, nullptr, 0);
    if (!image) {
        DeleteDC(dc);
        return false;
    }
    if (size.cx == w && size.cy == h) {
        std::memcpy(bits, pixels, size_t(w) * h * 4);
    } else {
        auto dst = static_cast<unsigned char *>(bits);
        for (int y = 0; y < size.cy; ++y) {
            int sy = std::max(0, (2*y + 1)*h*128 / int(size.cy) - 128);
            int top = sy >> 8, bottom = std::min(top + 1, h - 1), dy = sy & 255;
            for (int x = 0; x < size.cx; ++x) {
                int sx = std::max(0, (2*x + 1)*w*128 / int(size.cx) - 128);
                int left = sx >> 8, right = std::min(left + 1, w - 1), dx = sx & 255;
                for (int i = 0; i < 4; ++i) {
                    auto line = [&](int row) {
                        return pixels[(row*w + left)*4+i]*(256-dx) + pixels[(row*w + right)*4+i]*dx;
                    };
                    *dst++ = static_cast<unsigned char>((line(top)*(256-dy)+line(bottom)*dy+32768)>>16);
                }
            }
        }
    }
    auto old = SelectObject(dc, image);
    POINT origin{};
    BLENDFUNCTION blend{AC_SRC_OVER, 0, 255, AC_SRC_ALPHA};
    BOOL ok = UpdateLayeredWindow(hwnd, nullptr, &at, &size, dc, &origin, 0, &blend, ULW_ALPHA);
    SelectObject(dc, old);
    DeleteObject(image);
    DeleteDC(dc);
    return ok;
}
}

void Panel::hide() {
    renderer.close();
    fallback.hide();
    visible = pressed = 0;
    pressedIndex = -1;
    page = {};
    pick = {};
    bands.clear();
    if (window) {
        KillTimer(window, 1);
        if (IsWindowVisible(window))
            NotifyWinEvent(EVENT_OBJECT_IME_HIDE, window, OBJID_CLIENT, CHILDID_SELF);
        DestroyWindow(window);
        window = nullptr;
    }
    owner = nullptr;
}

void Panel::basic() {
    if (window && IsWindowVisible(window)) {
        ShowWindow(window, SW_HIDE);
        NotifyWinEvent(EVENT_OBJECT_IME_HIDE, window, OBJID_CLIENT, CHILDID_SELF);
    }
    visible = pressed = 0;
    bands.clear();
    fallback.show(owner, anchor, page);
}

void Panel::show(HWND parent, RECT rect, const Frame &input, HMODULE library, Pick action) {
    if (!parent || input.words.empty()) {
        hide();
        return;
    }
    if (input.native) {
        if (window)
            hide();
        fallback.show(parent, rect, input);
        return;
    }
    if (parent != owner || !window)
        hide();
    // Layout notifications often repeat while typing or scrolling. A move
    // within one DPI can reuse the uploaded surface and its hit regions.
    if (window && visible && visible == input.token && visible == page.token &&
        ownerDpi == GetDpiForWindow(parent) && input.theme == page.theme) {
        pick = std::move(action);
        if (EqualRect(&anchor, &rect)) return;
        anchor = rect;
        pressed = 0;
        RECT bounds{};
        POINT pos{};
        if (GetWindowRect(window, &bounds) &&
            position({bounds.right - bounds.left, bounds.bottom - bounds.top}, pos) &&
            SetWindowPos(window, nullptr, pos.x, pos.y, 0, 0,
                         SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE))
            return;
        action = std::move(pick);
    }
    module = library;
    owner = parent;
    if (!EqualRect(&anchor, &rect) || ownerDpi != GetDpiForWindow(parent) ||
        visible == input.token) visible = 0;
    anchor = rect;
    pick = std::move(action);
    page = input;
    page.commit.clear();
    pressed = 0;
    since = GetTickCount64();
    if (!window) {
        window = CreateWindowExW(WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW | WS_EX_LAYERED,
            L"STATIC", L"", WS_POPUP | SS_NOTIFY, 0, 0, 0, 0, owner, nullptr,
            GetModuleHandleW(nullptr), nullptr);
        if (!window || !SetWindowSubclass(window, events, 1, reinterpret_cast<DWORD_PTR>(this))) {
            if (window)
                DestroyWindow(window);
            window = nullptr;
            basic();
            return;
        }
    }
    tick();
}

bool Panel::position(SIZE size, POINT &pos) const {
    MONITORINFO monitor{};
    monitor.cbSize = sizeof(monitor);
    if (!GetMonitorInfoW(MonitorFromRect(&anchor, MONITOR_DEFAULTTONEAREST), &monitor))
        return false;
    const auto &r = monitor.rcWork;
    if (size.cx > r.right - r.left || size.cy > r.bottom - r.top)
        return false;
    LONG gap = MulDiv(3, ownerDpi ? int(ownerDpi) : 96, 96);
    LONG x = anchor.left - (centered ? size.cx / 2 : 0);
    LONG y = anchor.bottom + gap;
    if (y + size.cy > r.bottom)
        y = anchor.top - gap - size.cy;
    pos = {std::clamp(x, r.left, r.right - size.cx), std::clamp(y, r.top, r.bottom - size.cy)};
    return true;
}

bool Panel::draw() {
    const auto &data = renderer.output;
    if (data.size() < 12)
        return false;
    auto field = [&](size_t n) { return unsigned(data[n*2]) | (unsigned(data[n*2+1]) << 8); };
    unsigned w = field(0), h = field(1), count = field(5);
    if (!w || !h || w > 1152 || h > 384 || field(2) > 24 || field(3) > 1 ||
        !count || count > 1200 || data.size() != 12 + count*10 + w*h*4)
        return false;
    std::vector<Band> regions;
    regions.reserve(count);
    for (unsigned i = 6; i < 6 + count*5; i += 5) {
        Band area{field(i), field(i+1), field(i+2), field(i+3), field(i+4)};
        if (area.left >= area.right || area.right > w || area.top >= area.bottom ||
            area.bottom > h || area.index >= page.words.size())
            return false;
        regions.push_back(area);
    }
    MONITORINFO monitor{};
    monitor.cbSize = sizeof(monitor);
    if (!GetMonitorInfoW(MonitorFromRect(&anchor, MONITOR_DEFAULTTONEAREST), &monitor))
        return false;
    const auto &r = monitor.rcWork;
    LONG dpi = LONG(GetDpiForWindow(owner));
    dpi = dpi ? dpi : 96;
    dpi = std::min({dpi, 480L, (r.right-r.left)*96/LONG(w), (r.bottom-r.top)*96/LONG(h)});
    SIZE size{MulDiv(w,dpi,96), MulDiv(h,dpi,96)};
    if (size.cx < 1 || size.cy < 1)
        return false;
    ownerDpi = GetDpiForWindow(owner);
    centered = field(3) != 0;
    POINT pos{};
    if (!position(size, pos)) return false;
    if (!upload(window, pos, size, data.data()+12+count*10, int(w), int(h)))
        return false;
    width = w;
    height = h;
    fps = field(2);
    bands = std::move(regions);
    visible = page.token;
    fallback.hide();
    bool shown = IsWindowVisible(window);
    SetWindowPos(window, HWND_TOPMOST, 0, 0, 0, 0,
                 SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW);
    NotifyWinEvent(shown ? EVENT_OBJECT_IME_CHANGE : EVENT_OBJECT_IME_SHOW,
                   window, OBJID_CLIENT, CHILDID_SELF);
    return true;
}

void Panel::tick() {
    // Requests are serialized. A new key replaces the queued page, never an
    // in-flight buffer. Only a reply for the current engine revision can paint.
    UINT delay = 10;
    try {
        auto result = renderer.poll(module, page);
        if ((result == RenderPipe::Ready || result == RenderPipe::Unchanged) &&
            renderer.token == page.token) {
            if (result == RenderPipe::Unchanged && visible == page.token)
                delay = 350;
            else if (draw())
                delay = fps ? std::max(10u, 1000 / fps - 10) : 350;
            else
                result = RenderPipe::Failed;
        }
        if (result == RenderPipe::Failed) {
            renderer.close();
            basic();
            delay = 500;
        } else if (visible != page.token && GetTickCount64() - since >= 80) {
            basic();
        }
    } catch (...) {
        renderer.close();
        basic();
        delay = 500;
    }
    if (window && !SetTimer(window, 1, delay, nullptr))
        basic();
}

int Panel::hit(POINT p) const {
    RECT rc{};
    if (!visible || visible != page.token || !GetClientRect(window, &rc) || !PtInRect(&rc,p))
        return -1;
    unsigned x = (2*p.x+1)*width/(2*rc.right), y = (2*p.y+1)*height/(2*rc.bottom);
    for (auto it = bands.rbegin(); it != bands.rend(); ++it)
        if (x >= it->left && x < it->right && y >= it->top && y < it->bottom)
            return int(it->index);
    return -1;
}

LRESULT CALLBACK Panel::events(HWND hwnd, UINT msg, WPARAM wp, LPARAM lp, UINT_PTR, DWORD_PTR ref) {
    auto &self = *reinterpret_cast<Panel *>(ref);
    POINT point{GET_X_LPARAM(lp), GET_Y_LPARAM(lp)};
    switch (msg) {
    case WM_NCDESTROY:
        RemoveWindowSubclass(hwnd, events, 1);
        self.window = nullptr;
        break;
    case WM_MOUSEACTIVATE:
        return MA_NOACTIVATE;
    case WM_NCHITTEST:
        ScreenToClient(hwnd, &point);
        return self.hit(point) < 0 ? HTTRANSPARENT : HTCLIENT;
    case WM_LBUTTONDOWN:
        self.pressedIndex = self.hit(point);
        self.pressed = self.visible;
        return 0;
    case WM_LBUTTONUP: {
        int row = self.hit(point);
        auto token = self.pressed;
        self.pressed = 0;
        if (token && token == self.visible && row >= 0 && row == self.pressedIndex && self.pick) {
            auto callback = self.pick; // the edit session can destroy the window
            callback(token, unsigned(row));
        }
        return 0;
    }
    case WM_TIMER:
        if (wp == 1) {
            self.tick();
            return 0;
        }
        break;
    }
    return DefSubclassProc(hwnd, msg, wp, lp);
}
