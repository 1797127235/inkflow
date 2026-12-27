#pragma once
#include <windows.h>
#include <cstdint>
#include <string>
#include <vector>

inline constexpr uint32_t modeZh = 0x10000, modeEn = 0x10001;
inline constexpr uint32_t textPress = 0x10002, deletePress = 0x10003, enterPress = 0x10004;
struct Frame {
    bool handled{}, native{}, hasPrev{}, hasNext{};
    std::string theme;
    uint64_t token{};
    std::vector<unsigned char> visual;
    unsigned caret{}, selected{}, trailing{};
    std::wstring display, commit;
    std::vector<std::wstring> words;
};

HANDLE openPipe(HMODULE module, bool panel);

class Client {
    HANDLE pipe = INVALID_HANDLE_VALUE;
    DWORD transfer(bool writing, void *data, DWORD bytes, ULONGLONG deadline);

  public:
    std::string scene;
    bool privateMode{}, shift{}, paired{};
    Client() = default;
    Client(const Client &) = delete;
    Client &operator=(const Client &) = delete;
    ~Client() { reset(); }
    void reset();
    bool key(HMODULE module, uint32_t key, Frame &frame, uint64_t token = 0, uint32_t row = 0);
};
