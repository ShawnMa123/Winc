//! 无外部依赖的确定性哈希：64 位 FNV-1a 与标准 FIPS 180-4 SHA-256。
//!
//! `std` 的哈希器每次运行使用不同的种子，不能用于要写到磁盘上、或要跨进程比较的值（备份目录
//! 名、仓库配置的指纹、凭据和配置文件摘要）。哈希结果一旦写到磁盘上就不能再变：改动算法会使
//! 已有的备份目录找不到、已信任的仓库需要重新确认。

/// FNV-1a 的初始值（64 位的 offset basis，无单位）。
const OFFSET: u64 = 0xcbf2_9ce4_8422_2325;
/// FNV-1a 的乘数（64 位的 FNV prime，无单位）。
const PRIME: u64 = 0x0100_0000_01b3;

/// 逐段喂入字节的 FNV-1a 哈希器。
///
/// 分几次 [`Fnv::write`] 与把各段拼在一起一次写入的结果相同，因此无需先把各段拼成一个缓冲区。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Fnv(u64);

impl Default for Fnv {
    fn default() -> Self {
        Fnv::new()
    }
}

impl Fnv {
    /// 创建一个还没有喂入任何字节的哈希器。
    pub const fn new() -> Self {
        Fnv(OFFSET)
    }

    /// 依次喂入 `bytes` 中的全部字节。
    pub fn write(&mut self, bytes: &[u8]) {
        for &b in bytes {
            self.push(b);
        }
    }

    /// 喂入一个字节。
    pub fn push(&mut self, byte: u8) {
        self.0 = (self.0 ^ u64::from(byte)).wrapping_mul(PRIME);
    }

    /// 返回到目前为止喂入的全部字节的哈希值。
    pub const fn finish(self) -> u64 {
        self.0
    }
}

/// 返回 `bytes` 中全部字节的 FNV-1a 哈希值。
pub fn fnv(bytes: impl IntoIterator<Item = u8>) -> u64 {
    let mut hasher = Fnv::new();
    for b in bytes {
        hasher.push(b);
    }
    hasher.finish()
}

/// SHA-256 初始哈希向量（FIPS 180-4）。
const SHA256_H: [u32; 8] = [
    0x6a09_e667,
    0xbb67_ae85,
    0x3c6e_f372,
    0xa54f_f53a,
    0x510e_527f,
    0x9b05_688c,
    0x1f83_d9ab,
    0x5be0_cd19,
];

/// SHA-256 轮常量（前 64 个质数立方根的小数部分前 32 位，FIPS 180-4）。
const SHA256_K: [u32; 64] = [
    0x428a_2f98, 0x7137_4491, 0xb5c0_fbcf, 0xe9b5_dba5, 0x3956_c25b, 0x59f1_11f1, 0x923f_82a4,
    0xab1c_5ed5, 0xd807_aa98, 0x1283_5b01, 0x2431_85be, 0x550c_7dc3, 0x72be_5d74, 0x80de_b1fe,
    0x9bdc_06a7, 0xc19b_f174, 0xe49b_69c1, 0xefbe_4786, 0x0fc1_9dc6, 0x240c_a1cc, 0x2de9_2c6f,
    0x4a74_84aa, 0x5cb0_a9dc, 0x76f9_88da, 0x983e_5152, 0xa831_c66d, 0xb003_27c8, 0xbf59_7fc7,
    0xc6e0_0bf3, 0xd5a7_9147, 0x06ca_6351, 0x1429_2967, 0x27b7_0a85, 0x2e1b_2138, 0x4d2c_6dfc,
    0x5338_0d13, 0x650a_7354, 0x766a_0abb, 0x81c2_c92e, 0x9272_2c85, 0xa2bf_e8a1, 0xa81a_664b,
    0xc24b_8b70, 0xc76c_51a3, 0xd192_e819, 0xd699_0624, 0xf40e_3585, 0x106a_a070, 0x19a4_c116,
    0x1e37_6c08, 0x2748_774c, 0x34b0_bcb5, 0x391c_0cb3, 0x4ed8_aa4a, 0x5b9c_ca4f, 0x682e_6ff3,
    0x748f_82ee, 0x78a5_636f, 0x84c8_7814, 0x8cc7_0208, 0x90be_fffa, 0xa450_6ceb, 0xbef9_a3f7,
    0xc671_78f2,
];

/// 按 FIPS 180-4 规范压缩单个 64 字节消息块。
fn sha256_compress(state: &mut [u32; 8], block: &[u8; 64]) {
    let mut w = [0u32; 64];
    let (words, _) = block.as_chunks::<4>();
    for (slot, chunk) in w[..16].iter_mut().zip(words) {
        *slot = u32::from_be_bytes(*chunk);
    }
    for i in 16..64 {
        let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
        let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
        w[i] = w[i - 16]
            .wrapping_add(s0)
            .wrapping_add(w[i - 7])
            .wrapping_add(s1);
    }

    let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut h] = *state;
    for i in 0..64 {
        let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
        let ch = (e & f) ^ ((!e) & g);
        let temp1 = h
            .wrapping_add(s1)
            .wrapping_add(ch)
            .wrapping_add(SHA256_K[i])
            .wrapping_add(w[i]);
        let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
        let maj = (a & b) ^ (a & c) ^ (b & c);
        let temp2 = s0.wrapping_add(maj);

        h = g;
        g = f;
        f = e;
        e = d.wrapping_add(temp1);
        d = c;
        c = b;
        b = a;
        a = temp1.wrapping_add(temp2);
    }

    let next = [a, b, c, d, e, f, g, h];
    for (slot, delta) in state.iter_mut().zip(next) {
        *slot = slot.wrapping_add(delta);
    }
}

/// 计算 `data` 的标准 FIPS 180-4 SHA-256 摘要（32 字节）。
pub fn sha256(data: &[u8]) -> [u8; 32] {
    let mut state = SHA256_H;
    let (blocks, rem) = data.as_chunks::<64>();
    for block in blocks {
        sha256_compress(&mut state, block);
    }

    let mut tail = [0u8; 64];
    tail[..rem.len()].copy_from_slice(rem);
    tail[rem.len()] = 0x80;
    if rem.len() >= 56 {
        sha256_compress(&mut state, &tail);
        tail = [0u8; 64];
    }

    let bit_len = (data.len() as u64).wrapping_mul(8);
    tail[56..64].copy_from_slice(&bit_len.to_be_bytes());
    sha256_compress(&mut state, &tail);

    let mut digest = [0u8; 32];
    for (slot, word) in digest.as_chunks_mut::<4>().0.iter_mut().zip(state) {
        *slot = word.to_be_bytes();
    }
    digest
}

/// 计算 `data` 的 SHA-256 摘要并返回 64 位小写十六进制字符串。
pub fn sha256_hex(data: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let digest = sha256(data);
    let mut out = String::with_capacity(64);
    for byte in digest {
        out.push(char::from(HEX[usize::from(byte >> 4)]));
        out.push(char::from(HEX[usize::from(byte & 0x0f)]));
    }
    out
}

#[cfg(test)]
mod tests;
