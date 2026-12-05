// rea decompile_all
// name: FUN_0040baa0
// address: 0x40baa0
// body: available
// range: 0x40baa0-0x40bb28 inclusive
// range: 0x40bb40-0x40bb9c inclusive
// range: 0x40bba0-0x40bbd1 inclusive
// range: 0x40bc00-0x40bc5b inclusive
// range: 0x40bc60-0x40bc7f inclusive
// non_contiguous: true
// provider: Ghidra 12.2 (ghidra)
// analysis_profile: aeca87655413b72cac9c25d3bdcb7fa0c9a10a560db8df8f95afd8affa2e2776
// limitations: Ghidra Program checkpoint mode is enabled (REA_GHIDRA_CHECKPOINT_DIR). Opening the same target/profile automatically restores saved analysis, names, comments and types; no separate save or restore tool is needed. Restored analysis is retained state, not a fresh discovery.; REA saves initial completed analysis and metadata changes on normal close (close_binary in MCP). A failed save retains the live session for close retry. Cancellation or process failure can lose changes after the last successful save; unfinished initial auto-analysis is not resumable.; The live project is a temporary working copy. Checkpoints persist in REA_GHIDRA_CHECKPOINT_DIR; source executables and caller-selected source projects are not modified.; Default-space addresses use lowercase 0x-prefixed hexadecimal; other address spaces use <percent-encoded-space>:0x<hex>.; Restored owned Program /Users/t/.gemini/antigravity/scratch/kartrider-rs/re_evidence/ghidra_cache/c5e5d4f4f298623950e8ad2f5a31cb0c2a2eae1631f1ed8c47025f53941e4242/program-d8b682ea-d515-4964-b0e2-19e54aee4e2c.gzf (SHA-256 3b70dcbebd0b2eab75b823ec14ed257289c19e5a665f7cab22dc1117af74c8bb); auto-analysis was not rerun.; macOS sessions require a matching executable Ghidra native decompiler; REA checks for it but does not build native components or change Gatekeeper quarantine state.; Known provider defect ghidra-9996 (jump-table-flow-references-omitted): Ghidra 12.2 can omit jump-table flow references and emit incorrect decompiler output for clang -O0 x86-64 switches whose case labels start above zero. Upstream issue https://github.com/NationalSecurityAgency/ghidra/issues/9996 is closed by c93917a622211349998f641de54cfdbe0e0e5bee, milestone 12.2.1, which is not yet released. This limitation is recorded for parsed 12.2 releases whose patch is below 12.2.1, including a zero patch and a suffix, and clears on 12.2.1. REA's verified switch lane compiles with -O2 and does not cover this shape.; Known provider defect ghidra-10154 (jump-table-unrecovered-function-truncated): Ghidra 12.2 leaves an aarch64 switch unrecovered when it is a byte-offset bounded by and-0xff. The function body stops at the indirect branch. Upstream issue https://github.com/NationalSecurityAgency/ghidra/issues/10154 is open and names a Swift -O swift-enum switch; it has no fix commit and no milestone. REA reproduced the unrecovered jump table on the exact 12.2 build with an AArch64 ELF object of that instruction shape. A compare-bounded byte table still recovers. This record stays on every admitted build until a release is known to clear it.; Pseudocode is Ghidra decompiler output, not original source and not text-equivalent to Hopper output.; External functions and functions without an analyzable body return null; other decompiler failures remain explicit.
// pseudocode: provider-specific; not original source


int __cdecl FUN_0040baa0(int param_1,int param_2)

{
  int iVar1;
  longlong lVar2;
  int iVar3;
  int iVar4;
  uint *puVar5;
  uint *puVar6;
  uint *puVar7;
  uint uVar8;
  uint uVar9;
  uint uVar10;
  uint *puVar12;
  uint *puVar11;
  uint uVar13;
  uint *puVar14;
  uint *puVar15;
  int iVar16;
  int iVar17;
  uint uVar18;
  
  iVar16 = *(int *)(param_1 + 0x10);
  iVar1 = *(int *)(param_2 + 0x10);
  if (iVar16 < iVar1) {
    iVar17 = param_1;
    iVar3 = iVar1;
    iVar1 = iVar16;
  }
  else {
    iVar17 = param_2;
    param_2 = param_1;
    iVar3 = iVar16;
  }
  iVar16 = iVar3 + iVar1;
  iVar4 = FUN_0040b7a0((uint)(*(int *)(param_2 + 8) < iVar16) + *(int *)(param_2 + 4));
  if (iVar4 == 0) {
    return 0;
  }
  puVar14 = (uint *)(iVar4 + 0x14);
  puVar7 = puVar14 + iVar16;
  if (puVar14 < puVar7) {
    puVar5 = (uint *)(iVar4 + 0x18);
    *puVar14 = 0;
    if (puVar5 < puVar7) {
      if ((~(uint)puVar14 + (int)puVar7 >> 2 & 1) != 0) {
        *puVar5 = 0;
        puVar5 = (uint *)(iVar4 + 0x1c);
        if (puVar7 <= puVar5) goto LAB_0040bb54;
      }
      do {
        *puVar5 = 0;
        puVar6 = puVar5 + 2;
        puVar5[1] = 0;
        puVar5 = puVar6;
      } while (puVar6 < puVar7);
    }
  }
LAB_0040bb54:
  puVar7 = (uint *)(iVar17 + 0x14);
  puVar5 = puVar7 + iVar1;
  if (puVar7 < puVar5) {
    puVar6 = (uint *)(param_2 + 0x14) + iVar3;
    do {
      while( true ) {
        uVar13 = *puVar7;
        puVar7 = puVar7 + 1;
        if (uVar13 == 0) break;
        uVar18 = 0;
        puVar11 = (uint *)(param_2 + 0x14);
        puVar15 = puVar14;
        do {
          puVar12 = puVar11 + 1;
          lVar2 = (ulonglong)uVar13 * (ulonglong)*puVar11;
          uVar8 = (uint)lVar2;
          uVar9 = uVar8 + *puVar15;
          uVar10 = uVar9 + uVar18;
          uVar18 = (int)((ulonglong)lVar2 >> 0x20) + (uint)CARRY4(uVar8,*puVar15) +
                   (uint)CARRY4(uVar9,uVar18);
          *puVar15 = uVar10;
          puVar11 = puVar12;
          puVar15 = puVar15 + 1;
        } while (puVar12 < puVar6);
        uVar13 = (int)puVar6 + (-0x15 - param_2) & 0xfffffffc;
        if (puVar6 < (uint *)(param_2 + 0x15U)) {
          uVar13 = 0;
        }
        puVar14 = puVar14 + 1;
        *(uint *)((int)puVar14 + uVar13) = uVar18;
        if (puVar5 <= puVar7) goto LAB_0040bc56;
      }
      puVar14 = puVar14 + 1;
    } while (puVar7 < puVar5);
  }
LAB_0040bc56:
  if (0 < iVar16) {
    do {
      if (*(int *)(iVar4 + 0x10 + iVar16 * 4) != 0) break;
      iVar16 = iVar16 + -1;
    } while (iVar16 != 0);
  }
  *(int *)(iVar4 + 0x10) = iVar16;
  return iVar4;
}

