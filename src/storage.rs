use std::collections::HashMap;
use std::path::Path;

pub const ATTENDANCE_COLS: &[&str] = &[
    "id", "timestamp", "user_id", "name", "role", "research_circle",
    "action", "ip_address", "status",
];
pub const AUDIT_COLS: &[&str] = &["timestamp", "event", "user_id", "ip_address", "reason"];
pub const USER_COLS: &[&str] = &[
    "id", "email", "name", "role", "research_circle", "microsoft_id", "active", "password_hash",
];

pub fn sanitize(value: &str) -> String {
    if let Some(first) = value.chars().next() {
        if "=+-@\t\r\n".contains(first) {
            return format!("'{}", value);
        }
    }
    value.to_string()
}

pub fn ensure_workbook(path: &str) {
    if Path::new(path).exists() {
        return;
    }
    let mut book = umya_spreadsheet::new_file();
    // Rename default sheet to Attendance
    book.get_sheet_mut(&0).unwrap().set_name("Attendance");
    for (i, col) in ATTENDANCE_COLS.iter().enumerate() {
        book.get_sheet_by_name_mut("Attendance").unwrap()
            .get_cell_mut(((i as u32) + 1, 1)).set_value(*col);
    }
    // Audit sheet
    let _ = book.new_sheet("Audit");
    for (i, col) in AUDIT_COLS.iter().enumerate() {
        book.get_sheet_by_name_mut("Audit").unwrap()
            .get_cell_mut(((i as u32) + 1, 1)).set_value(*col);
    }
    // Users sheet
    let _ = book.new_sheet("Users");
    for (i, col) in USER_COLS.iter().enumerate() {
        book.get_sheet_by_name_mut("Users").unwrap()
            .get_cell_mut(((i as u32) + 1, 1)).set_value(*col);
    }
    // Config sheet
    let _ = book.new_sheet("Config");
    book.get_sheet_by_name_mut("Config").unwrap()
        .get_cell_mut((1, 1)).set_value("key");
    book.get_sheet_by_name_mut("Config").unwrap()
        .get_cell_mut((2, 1)).set_value("value");

    let _ = umya_spreadsheet::writer::xlsx::write(&book, path);
}

pub fn open_workbook(path: &str) -> umya_spreadsheet::Spreadsheet {
    ensure_workbook(path);
    umya_spreadsheet::reader::xlsx::read(path).unwrap()
}

pub fn save_workbook(book: &umya_spreadsheet::Spreadsheet, path: &str) {
    let tmp = format!("{}.tmp", path);
    if umya_spreadsheet::writer::xlsx::write(book, &tmp).is_ok() {
        if std::fs::rename(&tmp, path).is_err() {
            let _ = umya_spreadsheet::writer::xlsx::write(book, path);
            let _ = std::fs::remove_file(&tmp);
        }
    }
}

pub fn read_rows_from_book(book: &umya_spreadsheet::Spreadsheet, sheet_name: &str) -> Vec<HashMap<String, String>> {
    let sheet = match book.get_sheet_by_name(sheet_name) {
        Some(s) => s,
        None => return vec![],
    };
    let (max_col, max_row) = sheet.get_highest_column_and_row();
    if max_row < 1 {
        return vec![];
    }
    let mut header: Vec<String> = Vec::new();
    for c in 1..=max_col {
        let val = sheet.get_cell((c, 1))
            .map(|cell| cell.get_value().to_string())
            .unwrap_or_default();
        header.push(val);
    }
    let mut rows = Vec::new();
    for r in 2..=max_row {
        let mut row_map = HashMap::new();
        let mut any_value = false;
        for (ci, col_name) in header.iter().enumerate() {
            let val = sheet.get_cell(((ci as u32) + 1, r))
                .map(|cell| cell.get_value().to_string())
                .unwrap_or_default();
            if !val.is_empty() {
                any_value = true;
            }
            row_map.insert(col_name.clone(), val);
        }
        if any_value {
            rows.push(row_map);
        }
    }
    rows
}

pub fn read_rows(path: &str, sheet_name: &str) -> Vec<HashMap<String, String>> {
    ensure_workbook(path);
    let book = match umya_spreadsheet::reader::xlsx::read(path) {
        Ok(b) => b,
        Err(_) => return vec![],
    };
    read_rows_from_book(&book, sheet_name)
}

pub fn append_row_to_book(book: &mut umya_spreadsheet::Spreadsheet, sheet_name: &str, row: &[String]) {
    if book.get_sheet_by_name(sheet_name).is_none() {
        let _ = book.new_sheet(sheet_name);
    }
    let sheet = book.get_sheet_by_name_mut(sheet_name).unwrap();
    let (_, max_row) = sheet.get_highest_column_and_row();
    let new_row = max_row + 1;
    for (i, val) in row.iter().enumerate() {
        sheet.get_cell_mut(((i as u32) + 1, new_row)).set_value(sanitize(val));
    }
}

pub fn append_row(path: &str, sheet_name: &str, row: &[String]) {
    let mut book = open_workbook(path);
    append_row_to_book(&mut book, sheet_name, row);
    save_workbook(&book, path);
}

pub fn rewrite_users(path: &str, users: &[HashMap<String, String>]) {
    ensure_workbook(path);
    let mut book = umya_spreadsheet::reader::xlsx::read(path).unwrap();
    let sheet = book.get_sheet_by_name_mut("Users").unwrap();
    // Clear data rows (keep header row 1)
    let (_, max_row) = sheet.get_highest_column_and_row();
    for r in (2..=max_row).rev() {
        for c in 1..=(USER_COLS.len() as u32) {
            sheet.get_cell_mut((c, r)).set_value("");
        }
    }
    // Write new user rows starting at row 2
    for (ri, user) in users.iter().enumerate() {
        let row_idx = (ri as u32) + 2;
        for (ci, col) in USER_COLS.iter().enumerate() {
            let val = user.get(*col).cloned().unwrap_or_default();
            sheet.get_cell_mut(((ci as u32) + 1, row_idx)).set_value(sanitize(&val));
        }
    }
    let _ = umya_spreadsheet::writer::xlsx::write(&book, path);
}

pub fn get_wifi_config_in_book(
    book: &umya_spreadsheet::Spreadsheet,
    fallback_subnets: &[ipnet::IpNet],
) -> (bool, String, Vec<ipnet::IpNet>) {
    let rows = read_rows_from_book(book, "Config");
    let mut enabled = true;
    let mut wifi_name = "KI Re WiFi".to_string();
    let mut subnets: Vec<ipnet::IpNet> = Vec::new();
    for r in &rows {
        let k = r.get("key").map(|s| s.trim()).unwrap_or("");
        let v = r.get("value").map(|s| s.trim()).unwrap_or("");
        match k {
            "wifi_gate_enabled" => enabled = matches!(v.to_lowercase().as_str(), "true" | "1" | "yes"),
            "wifi_name" if !v.is_empty() => wifi_name = v.to_string(),
            "wifi_subnets" if !v.is_empty() => {
                subnets = v.split(',').filter_map(|s| s.trim().parse().ok()).collect();
            }
            _ => {}
        }
    }
    if subnets.is_empty() {
        subnets = fallback_subnets.to_vec();
    }
    (enabled, wifi_name, subnets)
}

pub fn is_wifi_gate_enabled_in_book(book: &umya_spreadsheet::Spreadsheet) -> bool {
    get_wifi_config_in_book(book, &[]).0
}

pub fn is_wifi_gate_enabled(path: &str) -> bool {
    is_wifi_gate_enabled_in_book(&open_workbook(path))
}

fn upsert_config_in_book(book: &mut umya_spreadsheet::Spreadsheet, key: &str, val: &str) {
    if book.get_sheet_by_name("Config").is_none() {
        let _ = book.new_sheet("Config");
        let sheet = book.get_sheet_by_name_mut("Config").unwrap();
        sheet.get_cell_mut((1, 1)).set_value("key");
        sheet.get_cell_mut((2, 1)).set_value("value");
    }
    let sheet = book.get_sheet_by_name_mut("Config").unwrap();
    let (_, max_row) = sheet.get_highest_column_and_row();
    for r in 1..=max_row {
        let k = sheet.get_cell((1, r)).map(|c| c.get_value().to_string()).unwrap_or_default();
        if k == key {
            sheet.get_cell_mut((2, r)).set_value(val);
            return;
        }
    }
    let new_row = max_row + 1;
    sheet.get_cell_mut((1, new_row)).set_value(key);
    sheet.get_cell_mut((2, new_row)).set_value(val);
}

pub fn set_wifi_config(
    path: &str,
    enabled: Option<bool>,
    wifi_name: Option<&str>,
    wifi_subnets: Option<&str>,
) {
    let mut book = open_workbook(path);
    if let Some(en) = enabled {
        upsert_config_in_book(&mut book, "wifi_gate_enabled", if en { "true" } else { "false" });
    }
    if let Some(name) = wifi_name {
        let clean = name.trim();
        if !clean.is_empty() {
            upsert_config_in_book(&mut book, "wifi_name", &sanitize(clean));
        }
    }
    if let Some(subs) = wifi_subnets {
        upsert_config_in_book(&mut book, "wifi_subnets", subs.trim());
    }
    save_workbook(&book, path);
}

pub fn set_wifi_gate(path: &str, enabled: bool) {
    set_wifi_config(path, Some(enabled), None, None);
}

pub const DEFAULT_SEED_USERS: &[(&str, &str, &str, &str, &str, &str)] = &[
    ("U_DAKSH", "dakshinamurthy.23tt@kct.ac.in", "Dakshinamurthy", "super_admin", "Management Team", "Daksh@123"),
    ("U001", "mentor@kct.edu", "Dr. Anita Rao", "mentor", "Bioscience Research Circle", "mentor123"),
    ("U002", "lead@kct.edu", "Rahul Mehta", "lead", "Textile Research Circle", "lead123"),
    ("U003", "intern@kct.edu", "Sneha Iyer", "research intern", "Bioscience Research Circle", "intern123"),
    ("U004", "assoc@kct.edu", "Kiran Das", "research associate", "Management Team", "assoc123"),
];

pub fn seed_users(path: &str) {
    ensure_workbook(path);
    let users = read_rows(path, "Users");
    if !users.is_empty() {
        return;
    }
    for (uid, email, name, role, circle, password) in DEFAULT_SEED_USERS {
        let hash = bcrypt::hash(password, bcrypt::DEFAULT_COST).unwrap();
        append_row(path, "Users", &[
            uid.to_string(), email.to_string(), name.to_string(),
            role.to_string(), circle.to_string(), String::new(),
            "True".to_string(), hash,
        ]);
    }
}

pub fn audit_in_book(book: &mut umya_spreadsheet::Spreadsheet, event: &str, user_id: &str, ip: &str, reason: &str) {
    let now = chrono::Utc::now().to_rfc3339();
    append_row_to_book(book, "Audit", &[
        now, event.to_string(), user_id.to_string(),
        ip.to_string(), reason.to_string(),
    ]);
}

pub fn audit(path: &str, event: &str, user_id: &str, ip: &str, reason: &str) {
    let now = chrono::Utc::now().to_rfc3339();
    append_row(path, "Audit", &[
        now, event.to_string(), user_id.to_string(),
        ip.to_string(), reason.to_string(),
    ]);
}
