//! Reads and persists `item.txt`, `Profile/Launcher/SetRider/SetRiderItem/*.LA`,
//! `Profile/Launcher/MyRoom/*.LA`, and `Profile/cn/launcher.xml` matching `Launcher.exe`.

use std::fs;
use std::path::Path;

use kr_proto::protocol::{EQUIP_NAMES, ItemGrantRange, RiderState};

fn ensure_dir(path: &Path) {
    let _ = fs::create_dir_all(path);
}

fn load_or_init_i16(path: &Path, val: &mut i16) {
    if let Ok(text) = fs::read_to_string(path) {
        if let Ok(parsed) = text.trim().parse::<i32>() {
            *val = parsed as i16;
            return;
        }
    }
    let _ = fs::write(path, format!("{}", *val));
}

fn load_or_init_u8(path: &Path, val: &mut u8) {
    if let Ok(text) = fs::read_to_string(path) {
        if let Ok(parsed) = text.trim().parse::<u32>() {
            *val = parsed as u8;
            return;
        }
    }
    let _ = fs::write(path, format!("{}", *val));
}

fn load_or_init_str(path: &Path, val: &mut String) {
    if let Ok(text) = fs::read_to_string(path) {
        *val = text;
        return;
    }
    let _ = fs::write(path, val.as_bytes());
}

pub fn load_item_ranges(game_dir: &Path) -> Vec<ItemGrantRange> {
    let path = game_dir.join("item.txt");
    let Ok(contents) = fs::read_to_string(&path) else {
        eprintln!("item.txt not found -- no items will be granted");
        return Vec::new();
    };
    let mut out = Vec::new();
    for line in contents.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let parts: Vec<&str> = trimmed.split(',').collect();
        if parts.len() == 3 {
            if let (Ok(t), Ok(s), Ok(e)) = (
                parts[0].trim().parse::<u16>(),
                parts[1].trim().parse::<i32>(),
                parts[2].trim().parse::<i32>(),
            ) {
                if s < e {
                    out.push(ItemGrantRange {
                        item_type: t,
                        start_id: s,
                        end_id_exclusive: e,
                    });
                }
            }
        }
    }
    out
}

pub fn load_rider_state(game_dir: &Path) -> RiderState {
    let mut st = RiderState::default();
    let item_dir = game_dir.join("Profile/Launcher/SetRider/SetRiderItem");
    let room_dir = game_dir.join("Profile/Launcher/MyRoom");
    ensure_dir(&item_dir);
    ensure_dir(&room_dir);

    for (idx, name) in EQUIP_NAMES.iter().enumerate() {
        let p = item_dir.join(format!("{name}.LA"));
        load_or_init_i16(&p, &mut st.equipped[idx]);
    }
    load_or_init_i16(&room_dir.join("Set_MyRoom.LA"), &mut st.my_room);
    load_or_init_u8(&room_dir.join("Set_UseRoomPwd.LA"), &mut st.use_room_pwd);
    load_or_init_u8(&room_dir.join("Set_UseItemPwd.LA"), &mut st.use_item_pwd);
    load_or_init_str(&room_dir.join("Set_RoomPwd.LA"), &mut st.room_pwd);
    load_or_init_str(&room_dir.join("Set_ItemPwd.LA"), &mut st.item_pwd);
    load_or_init_i16(&room_dir.join("Set_MyRoomKart1.LA"), &mut st.my_room_kart1);
    load_or_init_i16(&room_dir.join("Set_MyRoomKart2.LA"), &mut st.my_room_kart2);

    st.item_ranges = load_item_ranges(game_dir);
    st
}

pub fn save_equipped(game_dir: &Path, state: &RiderState) {
    let item_dir = game_dir.join("Profile/Launcher/SetRider/SetRiderItem");
    ensure_dir(&item_dir);
    for (idx, name) in EQUIP_NAMES.iter().enumerate() {
        let p = item_dir.join(format!("{name}.LA"));
        let _ = fs::write(p, format!("{}", state.equipped[idx]));
    }
}

pub fn save_my_room(game_dir: &Path, state: &RiderState) {
    let room_dir = game_dir.join("Profile/Launcher/MyRoom");
    ensure_dir(&room_dir);
    let _ = fs::write(room_dir.join("Set_MyRoom.LA"), format!("{}", state.my_room));
    let _ = fs::write(
        room_dir.join("Set_UseRoomPwd.LA"),
        format!("{}", state.use_room_pwd),
    );
    let _ = fs::write(
        room_dir.join("Set_UseItemPwd.LA"),
        format!("{}", state.use_item_pwd),
    );
    let _ = fs::write(room_dir.join("Set_RoomPwd.LA"), state.room_pwd.as_bytes());
    let _ = fs::write(room_dir.join("Set_ItemPwd.LA"), state.item_pwd.as_bytes());
    let _ = fs::write(
        room_dir.join("Set_MyRoomKart1.LA"),
        format!("{}", state.my_room_kart1),
    );
    let _ = fs::write(
        room_dir.join("Set_MyRoomKart2.LA"),
        format!("{}", state.my_room_kart2),
    );
}
