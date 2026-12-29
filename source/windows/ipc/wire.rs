use inkflow_core::session::{self, KeyResult, Page};

#[allow(dead_code)]
#[path = "../../bindings/generated/pipe.rs"]
mod protocol;
pub use protocol::*;

#[derive(Debug, PartialEq)]
pub struct Key {
    pub code: u32,
    pub command: String,
    pub token: u64,
    pub row: u32,
    pub private: bool,
    pub shift: bool,
    pub paired: bool,
}

pub fn context(mut reader: impl std::io::Read) -> Option<(String, u64, bool)> {
    let mut header = [0; 14];
    reader.read_exact(&mut header).ok()?;
    if &header[..4] != CONTEXT || header[4] > 128 {
        return None;
    }
    let source = u64::from_le_bytes(header[6..].try_into().ok()?);
    if source == 0 || header[5] > 1 { return None; }
    let mut app = vec![0; header[4] as usize];
    reader.read_exact(&mut app).ok()?;
    let app = String::from_utf8(app).ok()?;
    (app.is_empty() || inkflow_core::valid_app(&app)).then_some((app, source, header[5] != 0))
}

pub fn request(bytes: &[u8; REQUEST]) -> Option<Key> {
    if bytes[20] > 7 {
        return None;
    }
    let key = Key {
        command: String::new(),
        code: u32::from_le_bytes(bytes[4..8].try_into().ok()?),
        token: u64::from_le_bytes(bytes[8..16].try_into().ok()?),
        row: u32::from_le_bytes(bytes[16..20].try_into().ok()?),
        private: bytes[20] & 1 != 0,
        shift: bytes[20] & 2 != 0,
        paired: bytes[20] & 4 != 0,
    };
    let valid = match key.code {
        session::PREV | session::NEXT => key.row == 0,
        COMMITTED => (1..=65536).contains(&key.row) && key.token==0 && bytes[20]==0,
        FOCUS | BLUR | MODE_ZH | MODE_EN | TEXT_PRESS | DELETE_PRESS | ENTER_PRESS => {
            key.row == 0 && key.token == 0 && bytes[20] == 0
        }
        session::UI => key.token != 0 && (1..=session::COMMAND_BYTES).contains(&(key.row as usize)),
        session::POLL => key.row == 0 && key.token != 0,
        session::PICK | session::HIGHLIGHT => key.row < session::MAX_CANDIDATES as u32 && key.token != 0,
        session::REMOVE | session::FIRST | session::LAST => {
            key.row < session::MAX_CANDIDATES as u32 && key.token != 0
        }
        32..=126
        | session::UP..=session::ENTER
        | session::FINISH
        | session::PUNCT..=session::DATE
        | session::CHAIZI..=session::SYLLABLE_RIGHT
        | session::F1..=session::F8
        | session::COMMIT_RAW
        | session::ERASE_SYLLABLE => key.row == 0 && key.token == 0,
        _ => false,
    };
    (&bytes[..4] == MAGIC && valid).then_some(key)
}

pub fn empty() -> Vec<u8> {
    [MAGIC.as_slice(), &[0; 4]].concat()
}

// The last section is independently decodable by the renderer. It omits the
// committed text and engine token. All strings have a u16 length in UTF-16 units.
pub fn reply(page: &Page, result: &KeyResult, trailing: bool) -> Option<Vec<u8>> {
    let caret = page.display.get(..page.caret)?.encode_utf16().count();
    let mut bytes = Vec::with_capacity(256);
    bytes.extend_from_slice(MAGIC);
    bytes.extend_from_slice(&[0; 4]);
    bytes.extend_from_slice(&page.token.to_le_bytes());
    // Keep navigation outside the theme payload. The page number supplies has-prev.
    let actions = page
        .actions
        .get(page.selected as usize)
        .copied()
        .unwrap_or(0) as u16;
    let mut flags = actions << ACTION_SHIFT;
    if page.pending {
        flags |= PENDING;
    }
    if result.handled {
        flags |= HANDLED;
    }
    if trailing {
        flags |= TRAILING;
    }
    if page.has_next {
        flags |= HAS_NEXT;
    }
    if page.tool != 0 {
        flags |= TOOL;
    }
    if page.url {
        flags |= URL;
    }
    if page.tool == session::EXPRESSION {
        flags |= CALCULATOR;
    }
    bytes.extend_from_slice(&flags.to_le_bytes());
    bytes.extend_from_slice(&u16::try_from(caret).ok()?.to_le_bytes());
    bytes.extend_from_slice(&(page.button_count() as u16).to_le_bytes());
    string(&mut bytes, page.status())?;
    string(&mut bytes, &page.display)?;
    string(&mut bytes, result.commit.as_deref().unwrap_or(""))?;
    bytes.extend_from_slice(&(page.selected as u16).to_le_bytes());
    bytes.extend_from_slice(&(page.words.len() as u16).to_le_bytes());
    bytes.extend_from_slice(&(1 + page.offset / page.size.max(1)).to_le_bytes());
    string(&mut bytes, &page.details.to_string())?;
    for (word, note) in page.words.iter().zip(&page.annotations) {
        string(&mut bytes, word)?;
        string(&mut bytes, note)?;
    }
    let size = (bytes.len() - 8) as u32;
    bytes[4..8].copy_from_slice(&size.to_le_bytes());
    Some(bytes)
}

fn string(bytes: &mut Vec<u8>, s: &str) -> Option<()> {
    let len = u16::try_from(s.encode_utf16().count()).ok()?;
    if bytes.len() + 2 + 2 * usize::from(len) > MAX_BYTES || s.contains('\0') {
        return None;
    }
    bytes.extend_from_slice(&len.to_le_bytes());
    bytes.extend(s.encode_utf16().flat_map(u16::to_le_bytes));
    Some(())
}
