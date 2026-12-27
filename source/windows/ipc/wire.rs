use inkflow_core::session::{self, Session};

pub const MAGIC: &[u8; 4] = b"IF03";
pub const MAX_BYTES: usize = 32768;

#[derive(Debug, PartialEq)]
pub struct Key {
    code: u32,
    token: u64,
    row: u32,
    scene: String,
    private: bool,
    shift: bool,
    paired: bool,
}

// Tray-only notification, without key data, scene or composition.
const MODE_ZH: u32 = 0x10000;
const MODE_EN: u32 = 0x10001;
const TEXT_PRESS: u32 = 0x10002;
const DELETE_PRESS: u32 = 0x10003;
const ENTER_PRESS: u32 = 0x10004;
pub const REQUEST: usize = 70;
pub fn request(bytes: &[u8; REQUEST]) -> Option<Key> {
    let scene = std::str::from_utf8(bytes[22..].get(..bytes[21] as usize)?).ok()?;
    if bytes[20] > 7
        || !scene
            .chars()
            .all(|c| c.is_alphanumeric() || "_-".contains(c))
    {
        return None;
    }
    let key = Key {
        code: u32::from_le_bytes(bytes[4..8].try_into().ok()?),
        token: u64::from_le_bytes(bytes[8..16].try_into().ok()?),
        row: u32::from_le_bytes(bytes[16..20].try_into().ok()?),
        scene: scene.into(),
        private: bytes[20] & 1 != 0,
        shift: bytes[20] & 2 != 0,
        paired: bytes[20] & 4 != 0,
    };
    let valid = match key.code {
        session::PREV | session::NEXT => key.row == 0,
        MODE_ZH | MODE_EN | TEXT_PRESS | DELETE_PRESS | ENTER_PRESS => {
            key.row == 0 && key.token == 0 && bytes[20] == 0 && scene.is_empty()
        }
        session::PICK..=session::LAST => key.row < 9 && key.token != 0,
        32..=126
        | session::UP..=session::EDIT_RIGHT
        | session::FINISH..=session::READING
        | session::COMMIT_RAW
        | session::ERASE_SYLLABLE => key.row == 0 && key.token == 0,
        _ => false,
    };
    (&bytes[..4] == MAGIC && valid).then_some(key)
}

// The last section is independently decodable by the renderer. It omits the
// committed text and engine token. All strings have a u16 length in UTF-16 units.
pub fn reply(session: &mut Session, key: Key) -> Option<Vec<u8>> {
    if matches!(
        key.code,
        MODE_ZH | MODE_EN | TEXT_PRESS | DELETE_PRESS | ENTER_PRESS
    ) {
        use session::SoundEvent;
        match key.code {
            MODE_ZH | MODE_EN => session.language_changed(key.code == MODE_ZH),
            ENTER_PRESS => session.text_press(SoundEvent::Enter),
            DELETE_PRESS => session.text_press(SoundEvent::Delete),
            _ => session.text_press(SoundEvent::Typing),
        }
        return Some([MAGIC.as_slice(), &[0; 4]].concat());
    }
    if session.page.raw.is_empty() && key.token == 0 {
        session.set_scene(&key.scene);
        session.set_private(key.private);
    }
    let (mut result, _) = match session.live_key(key.code, key.shift, key.token, key.row) {
        Ok(result) => result,
        Err(5) => return Some([MAGIC.as_slice(), &[0; 4]].concat()),
        Err(_) => return None,
    };
    let mut trailing = 0u16;
    if key.paired
        && !key.private
        && key.code < 128
        && (key.code as u8).is_ascii_punctuation()
        && session.page.display.is_empty()
        && let Some(commit) = result.commit.as_mut()
        && let Some(index) = commit
            .chars()
            .last()
            .and_then(|c| "（【〖《〈“‘「『".chars().position(|open| open == c))
    {
        commit.push("）】〗》〉”’」』".chars().nth(index)?);
        session.paired(key.code as u8);
        trailing = 1;
    }
    let page = &session.page;
    let caret = page.display.get(..page.caret)?.encode_utf16().count();
    let mut bytes = Vec::with_capacity(256);
    bytes.extend_from_slice(MAGIC);
    bytes.extend_from_slice(&[0; 4]);
    bytes.extend_from_slice(&page.token.to_le_bytes());
    // Keep navigation outside the theme payload. The page number supplies has-prev.
    let flags = result.handled as u16 | trailing << 1 | (page.has_next as u16) << 2;
    bytes.extend_from_slice(&flags.to_le_bytes());
    bytes.extend_from_slice(&u16::try_from(caret).ok()?.to_le_bytes());
    string(&mut bytes, &page.display)?;
    string(&mut bytes, result.commit.as_deref().unwrap_or(""))?;
    bytes.extend_from_slice(&(page.selected as u16).to_le_bytes());
    bytes.extend_from_slice(&(page.words.len() as u16).to_le_bytes());
    bytes.extend_from_slice(&(1 + page.offset / page.size.max(1)).to_le_bytes());
    string(&mut bytes, &page.raw)?;
    for word in &page.words {
        string(&mut bytes, word)?;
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

#[test]
fn only_keyboard_and_token_bound_picks() {
    let mut data = [0; REQUEST];
    data[..4].copy_from_slice(MAGIC);
    data[4] = b'a';
    assert_eq!(request(&data).unwrap().code, 97);
    data[3] = b'1';
    assert_eq!(request(&data), None);
    data[3] = b'3';
    data[4..8].copy_from_slice(&session::PICK.to_le_bytes());
    assert_eq!(request(&data), None);
    data[8] = 1;
    assert_eq!(request(&data).unwrap().row, 0);
    data[16] = 9;
    assert_eq!(request(&data), None);
}

#[test]
fn feedback_has_no_input_payload() {
    for event in [TEXT_PRESS, DELETE_PRESS, ENTER_PRESS] {
        let mut data = [0; REQUEST];
        data[..4].copy_from_slice(MAGIC);
        data[4..8].copy_from_slice(&event.to_le_bytes());
        assert_eq!(request(&data).unwrap().code, event);
        for i in [8, 16, 20, 21] {
            data[i] = 1;
            data[22] = b'a';
            assert!(request(&data).is_none());
            data[i] = 0;
        }
    }
}

#[test]
fn scene_and_privacy() {
    let mut data = [0; REQUEST];
    data[..4].copy_from_slice(MAGIC);
    data[4] = b'a';
    data[20] = 3;
    data[21] = 6;
    data[22..28].copy_from_slice("办公".as_bytes());
    let k = request(&data).unwrap();
    assert!(k.private && k.shift && k.scene == "办公");
    for length in [5, 49, 255] {
        data[21] = length;
        assert!(request(&data).is_none());
    }
}
