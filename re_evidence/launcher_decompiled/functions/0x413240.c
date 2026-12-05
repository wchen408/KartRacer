// rea decompile_all
// name: FUN_00413240
// address: 0x413240
// body: available
// range: 0x413240-0x4133a2 inclusive
// range: 0x4133a8-0x4133ad inclusive
// non_contiguous: true
// provider: Ghidra 12.2 (ghidra)
// analysis_profile: aeca87655413b72cac9c25d3bdcb7fa0c9a10a560db8df8f95afd8affa2e2776
// limitations: Ghidra Program checkpoint mode is enabled (REA_GHIDRA_CHECKPOINT_DIR). Opening the same target/profile automatically restores saved analysis, names, comments and types; no separate save or restore tool is needed. Restored analysis is retained state, not a fresh discovery.; REA saves initial completed analysis and metadata changes on normal close (close_binary in MCP). A failed save retains the live session for close retry. Cancellation or process failure can lose changes after the last successful save; unfinished initial auto-analysis is not resumable.; The live project is a temporary working copy. Checkpoints persist in REA_GHIDRA_CHECKPOINT_DIR; source executables and caller-selected source projects are not modified.; Default-space addresses use lowercase 0x-prefixed hexadecimal; other address spaces use <percent-encoded-space>:0x<hex>.; Restored owned Program /Users/t/.gemini/antigravity/scratch/kartrider-rs/re_evidence/ghidra_cache/c5e5d4f4f298623950e8ad2f5a31cb0c2a2eae1631f1ed8c47025f53941e4242/program-d8b682ea-d515-4964-b0e2-19e54aee4e2c.gzf (SHA-256 3b70dcbebd0b2eab75b823ec14ed257289c19e5a665f7cab22dc1117af74c8bb); auto-analysis was not rerun.; macOS sessions require a matching executable Ghidra native decompiler; REA checks for it but does not build native components or change Gatekeeper quarantine state.; Known provider defect ghidra-9996 (jump-table-flow-references-omitted): Ghidra 12.2 can omit jump-table flow references and emit incorrect decompiler output for clang -O0 x86-64 switches whose case labels start above zero. Upstream issue https://github.com/NationalSecurityAgency/ghidra/issues/9996 is closed by c93917a622211349998f641de54cfdbe0e0e5bee, milestone 12.2.1, which is not yet released. This limitation is recorded for parsed 12.2 releases whose patch is below 12.2.1, including a zero patch and a suffix, and clears on 12.2.1. REA's verified switch lane compiles with -O2 and does not cover this shape.; Known provider defect ghidra-10154 (jump-table-unrecovered-function-truncated): Ghidra 12.2 leaves an aarch64 switch unrecovered when it is a byte-offset bounded by and-0xff. The function body stops at the indirect branch. Upstream issue https://github.com/NationalSecurityAgency/ghidra/issues/10154 is open and names a Swift -O swift-enum switch; it has no fix commit and no milestone. REA reproduced the unrecovered jump table on the exact 12.2 build with an AArch64 ELF object of that instruction shape. A compare-bounded byte table still recovers. This record stays on every admitted build until a release is known to clear it.; Pseudocode is Ghidra decompiler output, not original source and not text-equivalent to Hopper output.; External functions and functions without an analyzable body return null; other decompiler failures remain explicit.
// pseudocode: provider-specific; not original source


uint __cdecl FUN_00413240(uint *param_1,uint param_2,uint param_3)

{
  byte bVar1;
  uint uVar2;
  uint *puVar3;
  uint *puVar4;
  byte bVar5;
  uint uVar6;
  int iVar7;
  uint uVar8;
  uint uVar9;
  uint uVar10;
  uint uVar11;
  uint uVar12;
  uint uVar13;
  uint local_20;
  uint local_1c;
  uint local_18;
  uint local_14;
  
  uVar11 = param_2 >> 4;
  if (uVar11 == 0) {
    uVar12 = 0;
    uVar13 = 0;
  }
  else {
    uVar12 = uVar11 * 0x10;
    uVar13 = 0;
    puVar3 = param_1;
    do {
      uVar8 = puVar3[2];
      puVar4 = puVar3 + 4;
      uVar2 = puVar3[1];
      uVar6 = uVar8 ^ param_3 ^ 0x240397c1;
      *(char *)(puVar3 + 2) = (char)uVar6;
      uVar9 = uVar2 ^ param_3 ^ 0x8cbf12ac;
      *(char *)((int)puVar3 + 9) = (char)(uVar6 >> 8);
      uVar10 = *puVar3 ^ param_3 ^ 0x14b307c8;
      *(char *)(puVar3 + 1) = (char)uVar9;
      uVar13 = uVar13 ^ uVar8 ^ puVar3[3] ^ uVar2 ^ *puVar3;
      *(char *)((int)puVar3 + 5) = (char)(uVar9 >> 8);
      *(char *)puVar3 = (char)uVar10;
      *(char *)((int)puVar3 + 1) = (char)(uVar10 >> 8);
      *(char *)((int)puVar3 + 2) = (char)(uVar10 >> 0x10);
      *(char *)((int)puVar3 + 3) = (char)(uVar10 >> 0x18);
      *(char *)((int)puVar3 + 7) = (char)(uVar9 >> 0x18);
      *(char *)((int)puVar3 + 6) = (char)(uVar9 >> 0x10);
      uVar8 = puVar3[3] ^ param_3 ^ 0xf3bd29c0;
      *(char *)((int)puVar3 + 0xb) = (char)(uVar6 >> 0x18);
      *(char *)(puVar3 + 3) = (char)uVar8;
      *(char *)((int)puVar3 + 0xd) = (char)(uVar8 >> 8);
      *(char *)((int)puVar3 + 10) = (char)(uVar6 >> 0x10);
      *(char *)((int)puVar3 + 0xe) = (char)(uVar8 >> 0x10);
      *(char *)((int)puVar3 + 0xf) = (char)(uVar8 >> 0x18);
      puVar3 = puVar4;
    } while (puVar4 != param_1 + uVar11 * 4);
  }
  local_20 = param_3 ^ 0x14b307c8;
  local_1c = param_3 ^ 0x8cbf12ac;
  local_18 = param_3 ^ 0x240397c1;
  local_14 = param_3 ^ 0xf3bd29c0;
  if (uVar12 < param_2) {
    iVar7 = 0;
    do {
      bVar1 = *(byte *)((int)param_1 + iVar7 + uVar12);
      bVar5 = (byte)iVar7;
      *(byte *)((int)param_1 + iVar7 + uVar12) = bVar1 ^ *(byte *)((int)&local_20 + iVar7);
      iVar7 = iVar7 + 1;
      uVar13 = uVar13 ^ (uint)bVar1 << (bVar5 & 0x1f);
    } while (iVar7 != param_2 - uVar12);
  }
  return uVar13;
}

