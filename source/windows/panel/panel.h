#pragma once
#include "../ipc/render.h"
#include <functional>

class NativePanel {
    HWND window{};
    HFONT font{};
    unsigned dpi{};
  public:
    ~NativePanel() { hide(); }
    void hide();
    void show(HWND owner, RECT anchor, const Frame &page);
};

class Panel {
  public:
    // Candidate indices occupy 0..8. The last two targets belong to the host.
    static constexpr unsigned Previous = 9, Next = 10;
    using Pick = std::function<void(uint64_t, unsigned)>;
    ~Panel() { hide(); }
    void hide();
    void commit();
    void show(HWND owner, RECT anchor, const Frame &page,
              HMODULE module = nullptr, Pick pick = {});

  private:
    struct Band { unsigned left, top, right, bottom, index; };
    NativePanel fallback;
    RenderPipe renderer;
    HWND window{}, owner{};
    HMODULE module{};
    RECT anchor{};
    Frame page;
    Pick pick;
    std::vector<Band> bands;
    std::vector<unsigned char> feedback;
    bool celebrating{};
    POINT feedbackPos{};
    SIZE feedbackSize{};
    void advanceFeedback();
    uint64_t visible{}, pressed{};
    int pressedIndex = -1;
    int wheel{};
    unsigned width{}, height{}, fps{};
    ULONGLONG since{};
    UINT ownerDpi{};
    bool centered{};
    bool position(SIZE size, POINT &pos) const;
    bool draw();
    int hit(POINT p) const;
    void tick();
    void basic();
    static LRESULT CALLBACK events(HWND, UINT, WPARAM, LPARAM, UINT_PTR, DWORD_PTR);
};
