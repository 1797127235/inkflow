#include "render.h"
#include <cstring>

void RenderPipe::close() {
    if (pipe != INVALID_HANDLE_VALUE) {
        if (waiting) {
            DWORD ignored{};
            CancelIoEx(pipe, &op);
            GetOverlappedResult(pipe, &op, &ignored, TRUE);
        }
        CloseHandle(pipe);
    }
    pipe = INVALID_HANDLE_VALUE;
    waiting = false;
    offset = 0;
    stage = Idle;
    request.clear();
    output.clear();
}

RenderPipe::Result RenderPipe::poll(HMODULE module, const Frame &page) {
    if (stage == Idle) {
        if (pipe == INVALID_HANDLE_VALUE)
            pipe = openPipe(module, true);
        if (pipe == INVALID_HANDLE_VALUE || page.visual.empty() || page.theme.size() > 48 || page.visual.size() + page.theme.size() + 1 > 32768)
            return Failed;
        token = page.token;
        stage = Write;
        length = DWORD(1 + page.theme.size() + page.visual.size());
        request.resize(4 + length);
        std::memcpy(request.data(), &length, 4);
        request[4] = static_cast<unsigned char>(page.theme.size());
        std::memcpy(request.data() + 5, page.theme.data(), page.theme.size());
        std::memcpy(request.data() + 5 + page.theme.size(), page.visual.data(), page.visual.size());
        deadline = GetTickCount64() + 1500;
    }
    if (GetTickCount64() >= deadline)
        return Failed;

    while (stage != Idle) {
        DWORD done{};
        auto data = stage == Header ? reinterpret_cast<unsigned char *>(&length) :
                    stage == Pixels ? output.data() : request.data();
        DWORD total = stage == Header ? 4 : stage == Pixels ? length : DWORD(request.size());
        if (waiting) {
            if (!GetOverlappedResult(pipe, &op, &done, FALSE))
                return GetLastError() == ERROR_IO_INCOMPLETE ? Pending : Failed;
            waiting = false;
        } else {
            op = {};
            BOOL ok = stage == Write ?
                WriteFile(pipe, data + offset, total - offset, &done, &op) :
                ReadFile(pipe, data + offset, total - offset, &done, &op);
            if (!ok) {
                waiting = GetLastError() == ERROR_IO_PENDING;
                return waiting ? Pending : Failed;
            }
        }
        if (!done || done > total - offset)
            return Failed;
        offset += done;
        if (offset < total)
            continue;
        offset = 0;
        if (stage == Write) {
            stage = Header;
        } else if (stage == Header) {
            if (!length && !output.empty()) {
                stage = Idle;
                return Unchanged;
            }
            if (length < 12 || length > 12 + 1200 * 10 + 1152 * 384 * 4)
                return Failed;
            output.resize(length);
            stage = Pixels;
        } else {
            stage = Idle;
        }
    }
    return Ready;
}
