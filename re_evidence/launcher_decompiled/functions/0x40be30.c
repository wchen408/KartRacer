// rea decompile_all
// name: FUN_0040be30
// address: 0x40be30
// body: available
// range: 0x40be30-0x40bfa1 inclusive
// range: 0x40bfb0-0x40bfbb inclusive
// non_contiguous: true
// provider: Ghidra 12.2 (ghidra)
// analysis_profile: aeca87655413b72cac9c25d3bdcb7fa0c9a10a560db8df8f95afd8affa2e2776
// limitations: Ghidra Program checkpoint mode is enabled (REA_GHIDRA_CHECKPOINT_DIR). Opening the same target/profile automatically restores saved analysis, names, comments and types; no separate save or restore tool is needed. Restored analysis is retained state, not a fresh discovery.; REA saves initial completed analysis and metadata changes on normal close (close_binary in MCP). A failed save retains the live session for close retry. Cancellation or process failure can lose changes after the last successful save; unfinished initial auto-analysis is not resumable.; The live project is a temporary working copy. Checkpoints persist in REA_GHIDRA_CHECKPOINT_DIR; source executables and caller-selected source projects are not modified.; Default-space addresses use lowercase 0x-prefixed hexadecimal; other address spaces use <percent-encoded-space>:0x<hex>.; Restored owned Program /Users/t/.gemini/antigravity/scratch/kartrider-rs/re_evidence/ghidra_cache/c5e5d4f4f298623950e8ad2f5a31cb0c2a2eae1631f1ed8c47025f53941e4242/program-d8b682ea-d515-4964-b0e2-19e54aee4e2c.gzf (SHA-256 3b70dcbebd0b2eab75b823ec14ed257289c19e5a665f7cab22dc1117af74c8bb); auto-analysis was not rerun.; macOS sessions require a matching executable Ghidra native decompiler; REA checks for it but does not build native components or change Gatekeeper quarantine state.; Known provider defect ghidra-9996 (jump-table-flow-references-omitted): Ghidra 12.2 can omit jump-table flow references and emit incorrect decompiler output for clang -O0 x86-64 switches whose case labels start above zero. Upstream issue https://github.com/NationalSecurityAgency/ghidra/issues/9996 is closed by c93917a622211349998f641de54cfdbe0e0e5bee, milestone 12.2.1, which is not yet released. This limitation is recorded for parsed 12.2 releases whose patch is below 12.2.1, including a zero patch and a suffix, and clears on 12.2.1. REA's verified switch lane compiles with -O2 and does not cover this shape.; Known provider defect ghidra-10154 (jump-table-unrecovered-function-truncated): Ghidra 12.2 leaves an aarch64 switch unrecovered when it is a byte-offset bounded by and-0xff. The function body stops at the indirect branch. Upstream issue https://github.com/NationalSecurityAgency/ghidra/issues/10154 is open and names a Swift -O swift-enum switch; it has no fix commit and no milestone. REA reproduced the unrecovered jump table on the exact 12.2 build with an AArch64 ELF object of that instruction shape. A compare-bounded byte table still recovers. This record stays on every admitted build until a release is known to clear it.; Pseudocode is Ghidra decompiler output, not original source and not text-equivalent to Hopper output.; External functions and functions without an analyzable body return null; other decompiler failures remain explicit.
// pseudocode: provider-specific; not original source


int __cdecl FUN_0040be30(undefined4 *param_1,uint param_2)

{
  sbyte sVar1;
  uint *puVar2;
  uint uVar3;
  int iVar4;
  uint uVar5;
  int iVar6;
  int iVar7;
  uint *puVar8;
  uint *puVar9;
  uint *puVar10;
  uint *puVar11;
  int local_20;
  
  iVar4 = param_1[1];
  iVar7 = (int)param_2 >> 5;
  local_20 = param_1[4] + iVar7;
  for (iVar6 = param_1[2]; iVar6 < local_20 + 1; iVar6 = iVar6 * 2) {
    iVar4 = iVar4 + 1;
  }
  iVar4 = FUN_0040b7a0(iVar4);
  if (iVar4 != 0) {
    puVar11 = (uint *)(iVar4 + 0x14);
    if (0 < iVar7) {
      puVar10 = (uint *)(iVar4 + 0x14 + iVar7 * 4);
      puVar2 = puVar11;
      if (((int)puVar10 - (int)puVar11 & 4U) == 0) goto LAB_0040bec0;
      *(undefined4 *)(iVar4 + 0x14) = 0;
      for (puVar2 = (uint *)(iVar4 + 0x18); puVar2 != puVar10; puVar2 = puVar2 + 2) {
LAB_0040bec0:
        *puVar2 = 0;
        puVar2[1] = 0;
      }
      puVar11 = puVar11 + iVar7;
    }
    puVar10 = param_1 + 5;
    puVar2 = puVar10 + param_1[4];
    if ((param_2 & 0x1f) == 0) {
      do {
        puVar9 = puVar11 + 1;
        puVar8 = puVar10 + 1;
        *puVar11 = *puVar10;
        if (puVar2 <= puVar8) break;
        puVar11 = puVar11 + 2;
        puVar10 = puVar10 + 2;
        *puVar9 = *puVar8;
      } while (puVar10 < puVar2);
    }
    else {
      sVar1 = (sbyte)(param_2 & 0x1f);
      uVar3 = 0;
      puVar8 = puVar11;
      do {
        puVar9 = puVar10 + 1;
        *puVar8 = uVar3 | *puVar10 << sVar1;
        uVar3 = *puVar10 >> (0x20U - sVar1 & 0x1f);
        puVar8 = puVar8 + 1;
        puVar10 = puVar9;
      } while (puVar9 < puVar2);
      uVar5 = (int)puVar2 + (-0x15 - (int)param_1) & 0xfffffffc;
      if (puVar2 < (uint *)((int)param_1 + 0x15)) {
        uVar5 = 0;
      }
      iVar6 = local_20 + 1;
      if (uVar3 == 0) {
        iVar6 = local_20;
      }
      *(uint *)((int)puVar11 + uVar5 + 4) = uVar3;
      local_20 = iVar6;
    }
    *(int *)(iVar4 + 0x10) = local_20;
    FUN_0040b890(param_1);
  }
  return iVar4;
}

