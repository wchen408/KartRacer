// rea decompile_all
// name: FUN_004097b0
// address: 0x4097b0
// body: available
// range: 0x4097b0-0x4098e3 inclusive
// range: 0x4098f0-0x40998c inclusive
// range: 0x409990-0x4099bd inclusive
// non_contiguous: true
// provider: Ghidra 12.2 (ghidra)
// analysis_profile: aeca87655413b72cac9c25d3bdcb7fa0c9a10a560db8df8f95afd8affa2e2776
// limitations: Ghidra Program checkpoint mode is enabled (REA_GHIDRA_CHECKPOINT_DIR). Opening the same target/profile automatically restores saved analysis, names, comments and types; no separate save or restore tool is needed. Restored analysis is retained state, not a fresh discovery.; REA saves initial completed analysis and metadata changes on normal close (close_binary in MCP). A failed save retains the live session for close retry. Cancellation or process failure can lose changes after the last successful save; unfinished initial auto-analysis is not resumable.; The live project is a temporary working copy. Checkpoints persist in REA_GHIDRA_CHECKPOINT_DIR; source executables and caller-selected source projects are not modified.; Default-space addresses use lowercase 0x-prefixed hexadecimal; other address spaces use <percent-encoded-space>:0x<hex>.; Restored owned Program /Users/t/.gemini/antigravity/scratch/kartrider-rs/re_evidence/ghidra_cache/c5e5d4f4f298623950e8ad2f5a31cb0c2a2eae1631f1ed8c47025f53941e4242/program-d8b682ea-d515-4964-b0e2-19e54aee4e2c.gzf (SHA-256 3b70dcbebd0b2eab75b823ec14ed257289c19e5a665f7cab22dc1117af74c8bb); auto-analysis was not rerun.; macOS sessions require a matching executable Ghidra native decompiler; REA checks for it but does not build native components or change Gatekeeper quarantine state.; Known provider defect ghidra-9996 (jump-table-flow-references-omitted): Ghidra 12.2 can omit jump-table flow references and emit incorrect decompiler output for clang -O0 x86-64 switches whose case labels start above zero. Upstream issue https://github.com/NationalSecurityAgency/ghidra/issues/9996 is closed by c93917a622211349998f641de54cfdbe0e0e5bee, milestone 12.2.1, which is not yet released. This limitation is recorded for parsed 12.2 releases whose patch is below 12.2.1, including a zero patch and a suffix, and clears on 12.2.1. REA's verified switch lane compiles with -O2 and does not cover this shape.; Known provider defect ghidra-10154 (jump-table-unrecovered-function-truncated): Ghidra 12.2 leaves an aarch64 switch unrecovered when it is a byte-offset bounded by and-0xff. The function body stops at the indirect branch. Upstream issue https://github.com/NationalSecurityAgency/ghidra/issues/10154 is open and names a Swift -O swift-enum switch; it has no fix commit and no milestone. REA reproduced the unrecovered jump table on the exact 12.2 build with an AArch64 ELF object of that instruction shape. A compare-bounded byte table still recovers. This record stays on every admitted build until a release is known to clear it.; Pseudocode is Ghidra decompiler output, not original source and not text-equivalent to Hopper output.; External functions and functions without an analyzable body return null; other decompiler failures remain explicit.
// pseudocode: provider-specific; not original source


uint __cdecl FUN_004097b0(int param_1,int param_2)

{
  uint *puVar1;
  int iVar2;
  longlong lVar3;
  uint uVar4;
  uint uVar5;
  uint uVar6;
  uint uVar7;
  uint *puVar8;
  uint *puVar9;
  uint *puVar11;
  uint *puVar10;
  int iVar12;
  uint uVar13;
  uint *puVar14;
  uint *puVar15;
  uint local_40;
  uint local_38;
  uint local_24;
  
  iVar2 = *(int *)(param_2 + 0x10);
  uVar4 = 0;
  if (iVar2 <= *(int *)(param_1 + 0x10)) {
    iVar12 = iVar2 + -1;
    puVar15 = (uint *)(param_2 + 0x14);
    puVar9 = (uint *)(param_1 + 0x14);
    puVar1 = puVar15 + iVar12;
    puVar14 = puVar9 + iVar12;
    uVar4 = *puVar14 / (*puVar1 + 1);
    if (*puVar1 + 1 <= *puVar14) {
      local_38 = 0;
      local_40 = 0;
      puVar8 = puVar9;
      puVar10 = puVar15;
      do {
        puVar11 = puVar10 + 1;
        lVar3 = (ulonglong)uVar4 * (ulonglong)*puVar10 + (ulonglong)local_38;
        uVar13 = (uint)lVar3;
        local_38 = (uint)((ulonglong)lVar3 >> 0x20);
        uVar5 = *puVar8 - uVar13;
        uVar6 = uVar5 - local_40;
        local_40 = -(uint)(uVar5 < local_40) - (uint)(*puVar8 < uVar13) & 1;
        *puVar8 = uVar6;
        puVar8 = puVar8 + 1;
        puVar10 = puVar11;
      } while (puVar11 <= puVar1);
      if (*puVar14 == 0) {
        if (puVar9 < puVar14 + -1) {
          do {
            if (puVar14[iVar12 - iVar2] != 0) break;
            iVar12 = iVar12 + -1;
          } while (iVar12 != (iVar2 + -2) - ((uint)((int)puVar14 + (-0x19 - param_1)) >> 2));
        }
        *(int *)(param_1 + 0x10) = iVar12;
      }
    }
    uVar5 = FUN_0040bfc0(param_1,param_2);
    if (-1 < (int)uVar5) {
      uVar5 = 0;
      uVar4 = uVar4 + 1;
      puVar14 = puVar9;
      do {
        puVar8 = puVar15 + 1;
        uVar6 = *puVar14;
        uVar13 = *puVar15;
        uVar7 = uVar6 - *puVar15;
        *puVar14 = uVar7 - uVar5;
        uVar5 = -(uint)(uVar7 < uVar5) - (uint)(uVar6 < uVar13) & 1;
        puVar14 = puVar14 + 1;
        puVar15 = puVar8;
      } while (puVar8 <= puVar1);
      puVar15 = puVar9 + iVar12;
      if (*puVar15 == 0) {
        if (puVar9 < puVar15 + -1) {
          iVar2 = iVar12 + -1;
          do {
            if (*(int *)(param_1 + 0x10 + iVar12 * 4) != 0) break;
            iVar12 = iVar12 + -1;
          } while (iVar12 != iVar2 - ((uint)((int)puVar15 + (-0x19 - param_1)) >> 2));
        }
        *(int *)(param_1 + 0x10) = iVar12;
      }
    }
  }
  return uVar4;
}

