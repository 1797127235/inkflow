#pragma once
#include <windows.h>
#include <cstdint>
#include <string>
#include <string_view>
#include <vector>

#include "../../bindings/generated/pipe.h"

struct Frame {
    bool pending{}, handled{}, native{}, panelPreedit{}, hasPrev{}, hasNext{};
    bool tool{}, url{}, calculator{};
    uint64_t token{};
    std::vector<unsigned char> visual;
    unsigned buttons{}, caret{}, selected{}, trailing{}, actions{};
    std::wstring status, display, commit;
    std::vector<std::wstring> words, annotations;
};

std::wstring installationRoot(HMODULE module);
HANDLE openPipe(HMODULE module, bool panel);

class Client {
    HANDLE pipe = INVALID_HANDLE_VALUE;
    DWORD transfer(bool writing, void *data, DWORD bytes, ULONGLONG deadline);

  public:
    uint64_t source{};
    bool privateMode{}, shift{}, paired{};
    Client() = default;
    Client(const Client &) = delete;
    Client &operator=(const Client &) = delete;
    ~Client() { reset(); }
    void reset();
    bool key(HMODULE module, uint32_t key, Frame &frame, uint64_t token = 0, uint32_t row = 0,
             std::string_view app = {}, std::string_view command = {});
};
