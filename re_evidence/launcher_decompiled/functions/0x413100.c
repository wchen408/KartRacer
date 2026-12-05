// rea decompile_all
// name: FUN_00413100
// address: 0x413100
// body: available
// range: 0x413100-0x413221 inclusive
// range: 0x413228-0x41322b inclusive
// non_contiguous: true
// provider: Ghidra 12.2 (ghidra)
// analysis_profile: aeca87655413b72cac9c25d3bdcb7fa0c9a10a560db8df8f95afd8affa2e2776
// limitations: Ghidra Program checkpoint mode is enabled (REA_GHIDRA_CHECKPOINT_DIR). Opening the same target/profile automatically restores saved analysis, names, comments and types; no separate save or restore tool is needed. Restored analysis is retained state, not a fresh discovery.; REA saves initial completed analysis and metadata changes on normal close (close_binary in MCP). A failed save retains the live session for close retry. Cancellation or process failure can lose changes after the last successful save; unfinished initial auto-analysis is not resumable.; The live project is a temporary working copy. Checkpoints persist in REA_GHIDRA_CHECKPOINT_DIR; source executables and caller-selected source projects are not modified.; Default-space addresses use lowercase 0x-prefixed hexadecimal; other address spaces use <percent-encoded-space>:0x<hex>.; Restored owned Program /Users/t/.gemini/antigravity/scratch/kartrider-rs/re_evidence/ghidra_cache/c5e5d4f4f298623950e8ad2f5a31cb0c2a2eae1631f1ed8c47025f53941e4242/program-d8b682ea-d515-4964-b0e2-19e54aee4e2c.gzf (SHA-256 3b70dcbebd0b2eab75b823ec14ed257289c19e5a665f7cab22dc1117af74c8bb); auto-analysis was not rerun.; macOS sessions require a matching executable Ghidra native decompiler; REA checks for it but does not build native components or change Gatekeeper quarantine state.; Known provider defect ghidra-9996 (jump-table-flow-references-omitted): Ghidra 12.2 can omit jump-table flow references and emit incorrect decompiler output for clang -O0 x86-64 switches whose case labels start above zero. Upstream issue https://github.com/NationalSecurityAgency/ghidra/issues/9996 is closed by c93917a622211349998f641de54cfdbe0e0e5bee, milestone 12.2.1, which is not yet released. This limitation is recorded for parsed 12.2 releases whose patch is below 12.2.1, including a zero patch and a suffix, and clears on 12.2.1. REA's verified switch lane compiles with -O2 and does not cover this shape.; Known provider defect ghidra-10154 (jump-table-unrecovered-function-truncated): Ghidra 12.2 leaves an aarch64 switch unrecovered when it is a byte-offset bounded by and-0xff. The function body stops at the indirect branch. Upstream issue https://github.com/NationalSecurityAgency/ghidra/issues/10154 is open and names a Swift -O swift-enum switch; it has no fix commit and no milestone. REA reproduced the unrecovered jump table on the exact 12.2 build with an AArch64 ELF object of that instruction shape. A compare-bounded byte table still recovers. This record stays on every admitted build until a release is known to clear it.; Pseudocode is Ghidra decompiler output, not original source and not text-equivalent to Hopper output.; External functions and functions without an analyzable body return null; other decompiler failures remain explicit.
// pseudocode: provider-specific; not original source


uint __cdecl FUN_00413100(uint *param_1,uint param_2,uint param_3)

{
  byte bVar1;
  uint *puVar2;
  uint *puVar3;
  byte bVar4;
  int iVar5;
  uint uVar6;
  uint uVar7;
  uint uVar8;
  uint uVar9;
  uint uVar10;
  uint local_20;
  uint local_1c;
  uint local_18;
  uint local_14;
  
  uVar8 = param_2 >> 4;
  if (uVar8 == 0) {
    uVar9 = 0;
    uVar10 = 0;
  }
  else {
    uVar9 = uVar8 * 0x10;
    uVar10 = 0;
    puVar2 = param_1;
    do {
      puVar3 = puVar2 + 4;
      uVar6 = *puVar2 ^ param_3 ^ 0x14b307c8;
      *(char *)puVar2 = (char)uVar6;
      *(char *)((int)puVar2 + 1) = (char)(uVar6 >> 8);
      *(char *)((int)puVar2 + 3) = (char)(uVar6 >> 0x18);
      *(char *)((int)puVar2 + 2) = (char)(uVar6 >> 0x10);
      uVar6 = puVar2[1] ^ param_3 ^ 0x8cbf12ac;
      *(char *)(puVar2 + 1) = (char)uVar6;
      *(char *)((int)puVar2 + 5) = (char)(uVar6 >> 8);
      *(char *)((int)puVar2 + 7) = (char)(uVar6 >> 0x18);
      uVar7 = param_3 ^ 0x240397c1 ^ puVar2[2];
      *(char *)((int)puVar2 + 6) = (char)(uVar6 >> 0x10);
      *(char *)(puVar2 + 2) = (char)uVar7;
      *(char *)((int)puVar2 + 9) = (char)(uVar7 >> 8);
      *(char *)((int)puVar2 + 10) = (char)(uVar7 >> 0x10);
      uVar6 = param_3 ^ 0xf3bd29c0 ^ puVar2[3];
      *(char *)((int)puVar2 + 0xb) = (char)(uVar7 >> 0x18);
      *(char *)(puVar2 + 3) = (char)uVar6;
      *(char *)((int)puVar2 + 0xd) = (char)(uVar6 >> 8);
      *(char *)((int)puVar2 + 0xe) = (char)(uVar6 >> 0x10);
      *(char *)((int)puVar2 + 0xf) = (char)(uVar6 >> 0x18);
      uVar10 = uVar10 ^ puVar2[1] ^ puVar2[2] ^ *puVar2 ^ uVar6;
      puVar2 = puVar3;
    } while (puVar3 != param_1 + uVar8 * 4);
  }
  local_20 = param_3 ^ 0x14b307c8;
  local_1c = param_3 ^ 0x8cbf12ac;
  local_18 = param_3 ^ 0x240397c1;
  local_14 = param_3 ^ 0xf3bd29c0;
  if (uVar9 < param_2) {
    iVar5 = 0;
    do {
      bVar1 = *(byte *)((int)param_1 + iVar5 + uVar9) ^ *(byte *)((int)&local_20 + iVar5);
      *(byte *)((int)param_1 + iVar5 + uVar9) = bVar1;
      bVar4 = (byte)iVar5;
      iVar5 = iVar5 + 1;
      uVar10 = uVar10 ^ (uint)bVar1 << (bVar4 & 0x1f);
    } while (iVar5 != param_2 - uVar9);
  }
  return uVar10;
}

