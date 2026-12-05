use std::env;
use std::fs;
use std::path::Path;

fn strip_wgsl_comments(src: &str) -> String {
    let mut out = String::with_capacity(src.len());
    for raw_line in src.lines() {
        let code = match raw_line.find("//") {
            Some(idx) => &raw_line[..idx],
            None => raw_line,
        };
        let trimmed = code.trim();
        if !trimmed.is_empty() {
            out.push_str(trimmed);
            out.push('\n');
        }
    }
    out
}

fn fnv1a64(bytes: &[u8]) -> u64 {
    let mut h = 0xcbf2_9ce4_8422_2325u64;
    for &b in bytes {
        h ^= b as u64;
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
    }
    h
}

fn next_mask(state: &mut u64) -> u8 {
    *state = state.wrapping_add(0x9e37_79b9_7f4a_7c15);
    let mut z = *state;
    z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    (z ^ (z >> 31)) as u8
}

fn encode_bytes(plain: &[u8], seed: u64) -> Vec<u8> {
    let mut st = seed;
    plain.iter().map(|&b| b ^ next_mask(&mut st)).collect()
}

fn main() {
    println!("cargo:rerun-if-env-changed=KR_BUILD_SALT");
    let salt = env::var("KR_BUILD_SALT").unwrap_or_else(|_| "kr-wgsl-v1".to_string());
    let base_seed = fnv1a64(salt.as_bytes());

    let shaders = [
        ("MAIN", "src/shader.wgsl"),
        ("POST", "src/shader_post.wgsl"),
        ("UI", "src/shader_ui.wgsl"),
        ("UPSCALE", "src/shader_upscale.wgsl"),
    ];

    let mut generated = String::from(
        "fn decode_shader(enc: &[u8], mut st: u64) -> String {\n\
         \tlet mut out = Vec::with_capacity(enc.len());\n\
         \tfor &b in enc {\n\
         \t\tst = st.wrapping_add(0x9e37_79b9_7f4a_7c15);\n\
         \t\tlet mut z = st;\n\
         \t\tz = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);\n\
         \t\tz = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);\n\
         \t\tout.push(b ^ ((z ^ (z >> 31)) as u8));\n\
         \t}\n\
         \tString::from_utf8(out).unwrap_or_default()\n\
         }\n",
    );

    for (name, path) in shaders {
        println!("cargo:rerun-if-changed={path}");
        let raw = fs::read_to_string(path).unwrap_or_else(|e| panic!("read {path}: {e}"));
        let stripped = strip_wgsl_comments(&raw);
        let seed = base_seed ^ fnv1a64(name.as_bytes()).rotate_left(13);
        let enc = encode_bytes(stripped.as_bytes(), seed);

        generated.push_str(&format!("const {name}_SEED: u64 = 0x{seed:016x};\n"));
        generated.push_str(&format!("const {name}_ENC: &[u8] = &["));
        for (i, b) in enc.iter().enumerate() {
            if i % 24 == 0 {
                generated.push('\n');
            }
            generated.push_str(&format!("{b},"));
        }
        generated.push_str("\n];\n");
        generated.push_str(&format!(
            "pub fn wgsl_{}() -> String {{ decode_shader({name}_ENC, {name}_SEED) }}\n",
            name.to_ascii_lowercase()
        ));
    }

    let out_dir = env::var("OUT_DIR").expect("OUT_DIR");
    fs::write(Path::new(&out_dir).join("shaders_enc.rs"), generated).expect("write shaders_enc.rs");
}
