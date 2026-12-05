// rea decompile_all
// name: FUN_00411220
// address: 0x411220
// body: available
// range: 0x411220-0x4112a5 inclusive
// range: 0x4112b0-0x411330 inclusive
// range: 0x411338-0x41135b inclusive
// range: 0x411360-0x411385 inclusive
// range: 0x411390-0x4113b7 inclusive
// non_contiguous: true
// provider: Ghidra 12.2 (ghidra)
// analysis_profile: aeca87655413b72cac9c25d3bdcb7fa0c9a10a560db8df8f95afd8affa2e2776
// limitations: Ghidra Program checkpoint mode is enabled (REA_GHIDRA_CHECKPOINT_DIR). Opening the same target/profile automatically restores saved analysis, names, comments and types; no separate save or restore tool is needed. Restored analysis is retained state, not a fresh discovery.; REA saves initial completed analysis and metadata changes on normal close (close_binary in MCP). A failed save retains the live session for close retry. Cancellation or process failure can lose changes after the last successful save; unfinished initial auto-analysis is not resumable.; The live project is a temporary working copy. Checkpoints persist in REA_GHIDRA_CHECKPOINT_DIR; source executables and caller-selected source projects are not modified.; Default-space addresses use lowercase 0x-prefixed hexadecimal; other address spaces use <percent-encoded-space>:0x<hex>.; Restored owned Program /Users/t/.gemini/antigravity/scratch/kartrider-rs/re_evidence/ghidra_cache/c5e5d4f4f298623950e8ad2f5a31cb0c2a2eae1631f1ed8c47025f53941e4242/program-d8b682ea-d515-4964-b0e2-19e54aee4e2c.gzf (SHA-256 3b70dcbebd0b2eab75b823ec14ed257289c19e5a665f7cab22dc1117af74c8bb); auto-analysis was not rerun.; macOS sessions require a matching executable Ghidra native decompiler; REA checks for it but does not build native components or change Gatekeeper quarantine state.; Known provider defect ghidra-9996 (jump-table-flow-references-omitted): Ghidra 12.2 can omit jump-table flow references and emit incorrect decompiler output for clang -O0 x86-64 switches whose case labels start above zero. Upstream issue https://github.com/NationalSecurityAgency/ghidra/issues/9996 is closed by c93917a622211349998f641de54cfdbe0e0e5bee, milestone 12.2.1, which is not yet released. This limitation is recorded for parsed 12.2 releases whose patch is below 12.2.1, including a zero patch and a suffix, and clears on 12.2.1. REA's verified switch lane compiles with -O2 and does not cover this shape.; Known provider defect ghidra-10154 (jump-table-unrecovered-function-truncated): Ghidra 12.2 leaves an aarch64 switch unrecovered when it is a byte-offset bounded by and-0xff. The function body stops at the indirect branch. Upstream issue https://github.com/NationalSecurityAgency/ghidra/issues/10154 is open and names a Swift -O swift-enum switch; it has no fix commit and no milestone. REA reproduced the unrecovered jump table on the exact 12.2 build with an AArch64 ELF object of that instruction shape. A compare-bounded byte table still recovers. This record stays on every admitted build until a release is known to clear it.; Pseudocode is Ghidra decompiler output, not original source and not text-equivalent to Hopper output.; External functions and functions without an analyzable body return null; other decompiler failures remain explicit.
// pseudocode: provider-specific; not original source


undefined8 __cdecl FUN_00411220(uint param_1,uint param_2,uint param_3,uint param_4)

{
  ulonglong uVar1;
  ulonglong uVar2;
  ulonglong uVar3;
  longlong lVar4;
  byte bVar5;
  int iVar6;
  byte bVar7;
  uint uVar8;
  uint uVar9;
  bool bVar10;
  uint local_20;
  uint local_14;
  
  local_14 = 0;
  local_20 = param_1;
  if ((int)param_2 < 0) {
    local_20 = -param_1;
    local_14 = 0xffffffff;
    param_2 = -(param_2 + (param_1 != 0));
  }
  if ((int)param_4 < 0) {
    local_14 = ~local_14;
    bVar10 = param_3 != 0;
    param_3 = -param_3;
    param_4 = -(param_4 + bVar10);
    if (param_4 != 0) {
      if (param_2 < param_4) goto LAB_0041137d;
      uVar9 = 0x1f;
      if (param_4 != 0) {
        for (; param_4 >> uVar9 == 0; uVar9 = uVar9 - 1) {
        }
      }
      uVar9 = uVar9 ^ 0x1f;
      if (uVar9 == 0) {
        uVar9 = 0;
        if ((param_4 < param_2) || (iVar6 = 0, param_3 <= local_20)) {
          iVar6 = 1;
        }
        goto LAB_0041128b;
      }
      goto LAB_004112c0;
    }
  }
  else if (param_4 != 0) {
    if (param_2 < param_4) {
LAB_0041137d:
      uVar9 = 0;
      iVar6 = 0;
      goto LAB_0041128b;
    }
    uVar9 = 0x1f;
    if (param_4 != 0) {
      for (; param_4 >> uVar9 == 0; uVar9 = uVar9 - 1) {
      }
    }
    uVar9 = uVar9 ^ 0x1f;
LAB_004112c0:
    bVar5 = (byte)uVar9;
    bVar7 = 0x20 - bVar5;
    uVar1 = (ulonglong)(param_4 << (bVar5 & 0x1f) | param_3 >> (bVar7 & 0x1f));
    uVar2 = CONCAT44(param_2 >> (bVar7 & 0x1f),
                     param_2 << (bVar5 & 0x1f) | local_20 >> (bVar7 & 0x1f));
    uVar3 = uVar2 / uVar1;
    iVar6 = (int)uVar3;
    uVar9 = (uint)(uVar2 % uVar1);
    lVar4 = (uVar3 & 0xffffffff) * (ulonglong)(param_3 << (bVar5 & 0x1f));
    uVar8 = (uint)((ulonglong)lVar4 >> 0x20);
    if ((uVar9 < uVar8) || ((local_20 << (bVar5 & 0x1f) < (uint)lVar4 && (uVar9 == uVar8)))) {
      iVar6 = iVar6 + -1;
    }
    uVar9 = 0;
    goto LAB_0041128b;
  }
  if (param_2 < param_3) {
    uVar9 = 0;
    iVar6 = (int)(CONCAT44(param_2,local_20) / (ulonglong)param_3);
  }
  else {
    if (param_3 == 0) {
      param_3 = 1 / 0;
    }
    uVar9 = param_2 / param_3;
    iVar6 = (int)(((ulonglong)param_2 % (ulonglong)param_3 << 0x20 | (ulonglong)local_20) /
                 (ulonglong)param_3);
  }
LAB_0041128b:
  if (local_14 != 0) {
    bVar10 = iVar6 != 0;
    iVar6 = -iVar6;
    uVar9 = -(uVar9 + bVar10);
  }
  return CONCAT44(uVar9,iVar6);
}

