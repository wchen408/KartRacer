// rea decompile_all
// name: FUN_00412d20
// address: 0x412d20
// body: available
// range: 0x412d20-0x412d68 inclusive
// range: 0x412d80-0x412dca inclusive
// range: 0x412dd0-0x412dfa inclusive
// range: 0x412e00-0x412e13 inclusive
// range: 0x412e18-0x412e32 inclusive
// range: 0x412e38-0x412e8e inclusive
// range: 0x412e90-0x412eb1 inclusive
// non_contiguous: true
// provider: Ghidra 12.2 (ghidra)
// analysis_profile: aeca87655413b72cac9c25d3bdcb7fa0c9a10a560db8df8f95afd8affa2e2776
// limitations: Ghidra Program checkpoint mode is enabled (REA_GHIDRA_CHECKPOINT_DIR). Opening the same target/profile automatically restores saved analysis, names, comments and types; no separate save or restore tool is needed. Restored analysis is retained state, not a fresh discovery.; REA saves initial completed analysis and metadata changes on normal close (close_binary in MCP). A failed save retains the live session for close retry. Cancellation or process failure can lose changes after the last successful save; unfinished initial auto-analysis is not resumable.; The live project is a temporary working copy. Checkpoints persist in REA_GHIDRA_CHECKPOINT_DIR; source executables and caller-selected source projects are not modified.; Default-space addresses use lowercase 0x-prefixed hexadecimal; other address spaces use <percent-encoded-space>:0x<hex>.; Restored owned Program /Users/t/.gemini/antigravity/scratch/kartrider-rs/re_evidence/ghidra_cache/c5e5d4f4f298623950e8ad2f5a31cb0c2a2eae1631f1ed8c47025f53941e4242/program-d8b682ea-d515-4964-b0e2-19e54aee4e2c.gzf (SHA-256 3b70dcbebd0b2eab75b823ec14ed257289c19e5a665f7cab22dc1117af74c8bb); auto-analysis was not rerun.; macOS sessions require a matching executable Ghidra native decompiler; REA checks for it but does not build native components or change Gatekeeper quarantine state.; Known provider defect ghidra-9996 (jump-table-flow-references-omitted): Ghidra 12.2 can omit jump-table flow references and emit incorrect decompiler output for clang -O0 x86-64 switches whose case labels start above zero. Upstream issue https://github.com/NationalSecurityAgency/ghidra/issues/9996 is closed by c93917a622211349998f641de54cfdbe0e0e5bee, milestone 12.2.1, which is not yet released. This limitation is recorded for parsed 12.2 releases whose patch is below 12.2.1, including a zero patch and a suffix, and clears on 12.2.1. REA's verified switch lane compiles with -O2 and does not cover this shape.; Known provider defect ghidra-10154 (jump-table-unrecovered-function-truncated): Ghidra 12.2 leaves an aarch64 switch unrecovered when it is a byte-offset bounded by and-0xff. The function body stops at the indirect branch. Upstream issue https://github.com/NationalSecurityAgency/ghidra/issues/10154 is open and names a Swift -O swift-enum switch; it has no fix commit and no milestone. REA reproduced the unrecovered jump table on the exact 12.2 build with an AArch64 ELF object of that instruction shape. A compare-bounded byte table still recovers. This record stays on every admitted build until a release is known to clear it.; Pseudocode is Ghidra decompiler output, not original source and not text-equivalent to Hopper output.; External functions and functions without an analyzable body return null; other decompiler failures remain explicit.
// pseudocode: provider-specific; not original source


void __cdecl FUN_00412d20(int *param_1,undefined2 *param_2,uint param_3)

{
  undefined1 uVar1;
  uint uVar2;
  int iVar3;
  byte bVar4;
  undefined2 uVar5;
  int iVar6;
  uint uVar7;
  uint uVar8;
  int iVar9;
  uint uVar10;
  
  if (param_1[3] == 0) {
    iVar9 = param_1[2];
    uVar2 = param_1[1];
    uVar7 = iVar9 + 4;
    if (uVar7 <= uVar2) {
      iVar3 = *param_1;
      iVar6 = 0;
      uVar8 = 0;
      do {
        iVar9 = iVar9 + 1;
        param_1[2] = iVar9;
        bVar4 = (byte)iVar6;
        iVar6 = iVar6 + 8;
        uVar8 = uVar8 | (uint)*(byte *)(iVar3 + -1 + iVar9) << (bVar4 & 0x1f);
      } while (iVar6 != 0x20);
      if (((int)uVar8 < 0) || (uVar2 - uVar7 < uVar8 * 2)) {
        param_1[3] = 1;
        if (param_3 == 0) {
          return;
        }
        *param_2 = 0;
        return;
      }
      if (uVar8 != 0) {
        iVar9 = 0;
        uVar10 = 0;
        uVar7 = 0;
        do {
          if (iVar9 == 0) {
            iVar9 = param_1[2];
            if (uVar2 < iVar9 + 2U) goto LAB_00412e84;
            param_1[2] = iVar9 + 1;
            uVar1 = *(undefined1 *)(iVar3 + iVar9);
            param_1[2] = iVar9 + 2U;
            uVar5 = CONCAT11(*(undefined1 *)(iVar3 + 1 + iVar9),uVar1);
          }
          else {
LAB_00412e84:
            param_1[3] = 1;
            uVar5 = 0;
          }
          if (uVar10 + 1 < param_3) {
            param_2[uVar10] = uVar5;
            uVar10 = uVar10 + 1;
          }
          uVar7 = uVar7 + 1;
          if (uVar7 == uVar8) goto LAB_00412de1;
          iVar9 = param_1[3];
        } while( true );
      }
      goto LAB_00412ddf;
    }
  }
  param_1[3] = 1;
LAB_00412ddf:
  uVar10 = 0;
LAB_00412de1:
  if (param_3 == 0) {
    return;
  }
  param_2[uVar10] = 0;
  return;
}

