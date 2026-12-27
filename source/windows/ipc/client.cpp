#include "client.h"
#include "reply.h"
#include <cstring>
#include <cwchar>

namespace {
// The TSF DLL and its server must be installed together. Verify before sending input.
bool sameInstallation(HMODULE module, HANDLE pipe, bool panel) {
    ULONG pid{};
    if (!GetNamedPipeServerProcessId(pipe, &pid))
        return false;
    HANDLE server = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, FALSE, pid);
    if (!server)
        return false;
    wchar_t path[1024], local[1024];
    DWORD length = ARRAYSIZE(path);
    BOOL ok = QueryFullProcessImageNameW(server, 0, path, &length);
    CloseHandle(server);
    DWORD count = GetModuleFileNameW(module, local, ARRAYSIZE(local));
    if (!ok || !count || count >= ARRAYSIZE(local))
        return false;
    std::wstring base(local);
    base.resize(base.find_last_of(L'\\') + 1);
    return !_wcsicmp((base + (panel ? L"InkFlow-Panel.exe" : L"InkFlow-Host.exe")).c_str(), path);
}

bool decode(const unsigned char *p, size_t size, Frame &out) {
    static_assert(sizeof(wchar_t) == 2);
    if (size < 26 || size % 2)
        return false;
    auto end = p + size;
    auto read = [&] {
        uint16_t value;
        std::memcpy(&value, p, 2);
        p += 2;
        return value;
    };
    auto text = [&](std::wstring &dest) {
        if (end - p < 2)
            return false;
        auto units = read();
        if (end - p < 2 * units)
            return false;
        dest.resize(units);
        std::memcpy(dest.data(), p, 2 * units);
        p += 2 * units;
        return dest.find(L'\0') == std::wstring::npos;
    };
    std::memcpy(&out.token, p, 8);
    p += 8;
    auto handled = read();
    out.handled = (handled & 1) != 0;
    out.trailing = (handled >> 1) & 1;
    out.hasNext = (handled & 4) != 0;
    out.caret = read();
    if (handled > 7 || !text(out.display) || out.caret > out.display.size() ||
        !text(out.commit) || out.trailing > out.commit.size() || end - p < 10)
        return false;
    out.visual.assign(p, end);
    out.selected = read();
    auto count = read();
    uint32_t number;
    std::memcpy(&number, p, sizeof(number));
    p += sizeof(number);
    if (!number) return false;
    out.hasPrev = number > 1;
    std::wstring raw;
    if (count > 9 || (count && out.selected >= count) || !text(raw))
        return false;
    out.words.resize(count);
    for (auto &word : out.words)
        if (!text(word))
            return false;
    return p == end;
}
}

void Client::reset() {
    if (pipe != INVALID_HANDLE_VALUE)
        CloseHandle(pipe);
    pipe = INVALID_HANDLE_VALUE;
}

HANDLE openPipe(HMODULE module, bool panel) {
    DWORD session{};
    if (!ProcessIdToSessionId(GetCurrentProcessId(), &session))
        return INVALID_HANDLE_VALUE;
    auto name = (panel ? LR"(\\.\pipe\InkFlow-Panel-v3-)" : LR"(\\.\pipe\InkFlow-v3-)") +
                std::to_wstring(session);
    for (int retry = 0; retry < 2; ++retry) {
        HANDLE pipe = CreateFileW(name.c_str(), GENERIC_READ | GENERIC_WRITE, 0, nullptr,
                                  OPEN_EXISTING, FILE_FLAG_OVERLAPPED | SECURITY_SQOS_PRESENT |
                                  SECURITY_IDENTIFICATION, nullptr);
        if (pipe != INVALID_HANDLE_VALUE) {
            if (sameInstallation(module, pipe, panel))
                return pipe;
            CloseHandle(pipe);
            break;
        }
        if (panel || GetLastError() != ERROR_PIPE_BUSY || !WaitNamedPipeW(name.c_str(), 15))
            break;
    }
    return INVALID_HANDLE_VALUE;
}

// There is only one outstanding operation on a connection. Drain cancelled I/O
// before reusing the stack buffer, even when completion raced the timeout.
DWORD Client::transfer(bool writing, void *data, DWORD bytes, ULONGLONG deadline) {
    OVERLAPPED op{};
    DWORD n{};
    BOOL done = writing ? WriteFile(pipe, data, bytes, &n, &op) : ReadFile(pipe, data, bytes, &n, &op);
    if (!done) {
        if (GetLastError() != ERROR_IO_PENDING)
            return 0;
        auto now = GetTickCount64();
        if (now >= deadline || WaitForSingleObject(pipe, DWORD(deadline - now)) != WAIT_OBJECT_0) {
            CancelIoEx(pipe, &op);
            GetOverlappedResult(pipe, &op, &n, TRUE);
            return 0;
        }
        if (!GetOverlappedResult(pipe, &op, &n, FALSE))
            return 0;
    }
    return n <= bytes ? n : 0;
}

bool Client::key(HMODULE module, uint32_t key, Frame &frame, uint64_t token, uint32_t row) {
    // A click must never start a new input session.
    if (pipe == INVALID_HANDLE_VALUE && token)
        return false;
    if (pipe == INVALID_HANDLE_VALUE)
        pipe = openPipe(module, false);
    if (pipe == INVALID_HANDLE_VALUE || scene.size() > 48)
        return false;
    uint32_t prefix[] = {0x33304649, key, uint32_t(token), uint32_t(token >> 32), row};
    unsigned char message[70]{};
    std::memcpy(message, prefix, sizeof(prefix));
    message[20] = (privateMode ? 1 : 0) | (shift ? 2 : 0) | (paired ? 4 : 0);
    message[21] = static_cast<unsigned char>(scene.size());
    std::memcpy(message + 22, scene.data(), scene.size());
    auto deadline = GetTickCount64() + 200;
    for (DWORD sent = 0; sent < sizeof(message);) {
        auto n = transfer(true, message + sent, DWORD(sizeof(message)) - sent, deadline);
        if (!n) {
            reset();
            return false;
        }
        sent += n;
    }
    auto read = [&](unsigned char *data, DWORD size) {
        return transfer(false, data, size, deadline);
    };
    auto consume = [&](const unsigned char *data, uint32_t size) {
        if (!size && (token || key == modeZh || key == modeEn || key == textPress ||
                      key == deletePress || key == enterPress)) {
            frame = {}; // stale click or mode notification
            return true;
        }
        return size && decode(data, size, frame);
    };
    if (inkflow::readReply(read, consume))
        return true;
    reset();
    return false;
}
