// rea decompile_all
// name: FUN_0040c040
// address: 0x40c040
// body: available
// range: 0x40c040-0x40c071 inclusive
// range: 0x40c080-0x40c0ad inclusive
// range: 0x40c0b0-0x40c122 inclusive
// range: 0x40c140-0x40c240 inclusive
// range: 0x40c248-0x40c26b inclusive
// range: 0x40c270-0x40c275 inclusive
// non_contiguous: true
// provider: Ghidra 12.2 (ghidra)
// analysis_profile: aeca87655413b72cac9c25d3bdcb7fa0c9a10a560db8df8f95afd8affa2e2776
// limitations: Ghidra Program checkpoint mode is enabled (REA_GHIDRA_CHECKPOINT_DIR). Opening the same target/profile automatically restores saved analysis, names, comments and types; no separate save or restore tool is needed. Restored analysis is retained state, not a fresh discovery.; REA saves initial completed analysis and metadata changes on normal close (close_binary in MCP). A failed save retains the live session for close retry. Cancellation or process failure can lose changes after the last successful save; unfinished initial auto-analysis is not resumable.; The live project is a temporary working copy. Checkpoints persist in REA_GHIDRA_CHECKPOINT_DIR; source executables and caller-selected source projects are not modified.; Default-space addresses use lowercase 0x-prefixed hexadecimal; other address spaces use <percent-encoded-space>:0x<hex>.; Restored owned Program /Users/t/.gemini/antigravity/scratch/kartrider-rs/re_evidence/ghidra_cache/c5e5d4f4f298623950e8ad2f5a31cb0c2a2eae1631f1ed8c47025f53941e4242/program-d8b682ea-d515-4964-b0e2-19e54aee4e2c.gzf (SHA-256 3b70dcbebd0b2eab75b823ec14ed257289c19e5a665f7cab22dc1117af74c8bb); auto-analysis was not rerun.; macOS sessions require a matching executable Ghidra native decompiler; REA checks for it but does not build native components or change Gatekeeper quarantine state.; Known provider defect ghidra-9996 (jump-table-flow-references-omitted): Ghidra 12.2 can omit jump-table flow references and emit incorrect decompiler output for clang -O0 x86-64 switches whose case labels start above zero. Upstream issue https://github.com/NationalSecurityAgency/ghidra/issues/9996 is closed by c93917a622211349998f641de54cfdbe0e0e5bee, milestone 12.2.1, which is not yet released. This limitation is recorded for parsed 12.2 releases whose patch is below 12.2.1, including a zero patch and a suffix, and clears on 12.2.1. REA's verified switch lane compiles with -O2 and does not cover this shape.; Known provider defect ghidra-10154 (jump-table-unrecovered-function-truncated): Ghidra 12.2 leaves an aarch64 switch unrecovered when it is a byte-offset bounded by and-0xff. The function body stops at the indirect branch. Upstream issue https://github.com/NationalSecurityAgency/ghidra/issues/10154 is open and names a Swift -O swift-enum switch; it has no fix commit and no milestone. REA reproduced the unrecovered jump table on the exact 12.2 build with an AArch64 ELF object of that instruction shape. A compare-bounded byte table still recovers. This record stays on every admitted build until a release is known to clear it.; Pseudocode is Ghidra decompiler output, not original source and not text-equivalent to Hopper output.; External functions and functions without an analyzable body return null; other decompiler failures remain explicit.
// pseudocode: provider-specific; not original source


int __cdecl FUN_0040c040(int param_1,int param_2)

{
  int *piVar1;
  uint *puVar2;
  uint *puVar3;
  uint uVar4;
  int iVar5;
  uint *puVar7;
  uint *puVar6;
  uint *puVar8;
  int iVar9;
  int *piVar10;
  uint *puVar11;
  uint uVar12;
  int iVar13;
  bool bVar14;
  int local_24;
  int local_20;
  
  iVar5 = *(int *)(param_2 + 0x10);
  bVar14 = *(int *)(param_1 + 0x10) - iVar5 < 0;
  iVar9 = param_1;
  if (*(int *)(param_1 + 0x10) == iVar5) {
    puVar2 = (uint *)(param_1 + 0x14U) + iVar5;
    puVar8 = (uint *)(param_2 + 0x14 + iVar5 * 4);
    do {
      puVar2 = puVar2 + -1;
      puVar8 = puVar8 + -1;
      bVar14 = *puVar2 < *puVar8;
      if (*puVar2 != *puVar8) {
        if (bVar14) {
          iVar9 = param_2;
        }
        else {
          param_1 = param_2;
        }
        goto LAB_0040c0c8;
      }
    } while ((uint *)(param_1 + 0x14U) < puVar2);
    local_24 = FUN_0040b7a0(0);
    if (local_24 != 0) {
      *(undefined4 *)(local_24 + 0x10) = 1;
      *(undefined4 *)(local_24 + 0x14) = 0;
    }
  }
  else {
    if (bVar14) {
      iVar9 = param_2;
    }
    else {
      param_1 = param_2;
    }
LAB_0040c0c8:
    local_24 = FUN_0040b7a0(*(int *)(iVar9 + 4));
    if (local_24 != 0) {
      puVar2 = (uint *)(iVar9 + 0x14);
      *(uint *)(local_24 + 0xc) = (uint)bVar14;
      local_20 = *(int *)(iVar9 + 0x10);
      uVar12 = 0;
      puVar3 = puVar2 + local_20;
      puVar8 = (uint *)(param_1 + 0x14) + *(int *)(param_1 + 0x10);
      piVar1 = (int *)(local_24 + 0x14);
      puVar6 = (uint *)(param_1 + 0x14);
      piVar10 = piVar1;
      puVar11 = puVar2;
      do {
        puVar7 = puVar6 + 1;
        uVar4 = *puVar11 - *puVar6;
        iVar5 = uVar4 - uVar12;
        uVar12 = -(uint)(uVar4 < uVar12) - (uint)(*puVar11 < *puVar6) & 1;
        *piVar10 = iVar5;
        puVar6 = puVar7;
        piVar10 = piVar10 + 1;
        puVar11 = puVar11 + 1;
      } while (puVar7 < puVar8);
      uVar4 = (int)puVar8 + (-0x15 - param_1) & 0xfffffffc;
      if (puVar8 < (uint *)(param_1 + 0x15)) {
        uVar4 = 0;
      }
      iVar13 = uVar4 + (int)piVar1;
      puVar8 = (uint *)(iVar9 + 0x18 + uVar4);
      if (puVar8 < puVar3) {
        puVar6 = puVar8;
        do {
          puVar11 = puVar6 + 1;
          iVar5 = *puVar6 - uVar12;
          uVar12 = -(uint)(*puVar6 < uVar12) & 1;
          *(int *)((int)puVar6 + ((int)piVar1 - (int)puVar2)) = iVar5;
          puVar6 = puVar11;
        } while (puVar11 < puVar3);
        iVar13 = iVar13 + 4 + ((int)puVar3 + (-1 - (int)puVar8) & 0xfffffffcU);
      }
      if (iVar5 == 0) {
        iVar5 = local_20 * -4;
        do {
          local_20 = local_20 + -1;
        } while (*(int *)(iVar13 + iVar5 + local_20 * 4) == 0);
      }
      *(int *)(local_24 + 0x10) = local_20;
    }
  }
  return local_24;
}

