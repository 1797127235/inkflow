// Generated from bindings/spec/protocol.json.
#pragma once
enum {
    RIME_OP_OPEN = 0,
    RIME_OP_CLOSE = 1,
    RIME_OP_KEY = 2,
    RIME_OP_SELECT = 3,
    RIME_OP_CLEAR = 4,
    RIME_OP_CARET = 5,
    RIME_OP_ASCII_PUNCT = 6,
    RIME_OP_HIGHLIGHT = 7,
    RIME_OP_DELETE = 8,
    RIME_OP_COMMIT = 9,
    RIME_OP_TOOL = 10,
    RIME_OP_RESULT = 11,
    RIME_OP_DISPATCH = 12,
    RIME_OP_PAGE = 13,
};
#define RIME_WIRE_REQUEST_WORDS 5
#define RIME_WIRE_MAX_SCHEMA_BYTES 64
#define RIME_WIRE_MAX_FIELD_BYTES 65536
#define RIME_WIRE_PROFILE_BUSY 0
#define RIME_WIRE_READY 2
