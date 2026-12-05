// rea decompile_all
// name: FUN_0040ed00
// address: 0x40ed00
// body: available
// range: 0x40ed00-0x40ed60 inclusive
// range: 0x40ed80-0x40ee4e inclusive
// range: 0x40ee50-0x40ee92 inclusive
// non_contiguous: true
// provider: Ghidra 12.2 (ghidra)
// analysis_profile: aeca87655413b72cac9c25d3bdcb7fa0c9a10a560db8df8f95afd8affa2e2776
// limitations: Ghidra Program checkpoint mode is enabled (REA_GHIDRA_CHECKPOINT_DIR). Opening the same target/profile automatically restores saved analysis, names, comments and types; no separate save or restore tool is needed. Restored analysis is retained state, not a fresh discovery.; REA saves initial completed analysis and metadata changes on normal close (close_binary in MCP). A failed save retains the live session for close retry. Cancellation or process failure can lose changes after the last successful save; unfinished initial auto-analysis is not resumable.; The live project is a temporary working copy. Checkpoints persist in REA_GHIDRA_CHECKPOINT_DIR; source executables and caller-selected source projects are not modified.; Default-space addresses use lowercase 0x-prefixed hexadecimal; other address spaces use <percent-encoded-space>:0x<hex>.; Restored owned Program /Users/t/.gemini/antigravity/scratch/kartrider-rs/re_evidence/ghidra_cache/c5e5d4f4f298623950e8ad2f5a31cb0c2a2eae1631f1ed8c47025f53941e4242/program-d8b682ea-d515-4964-b0e2-19e54aee4e2c.gzf (SHA-256 3b70dcbebd0b2eab75b823ec14ed257289c19e5a665f7cab22dc1117af74c8bb); auto-analysis was not rerun.; macOS sessions require a matching executable Ghidra native decompiler; REA checks for it but does not build native components or change Gatekeeper quarantine state.; Known provider defect ghidra-9996 (jump-table-flow-references-omitted): Ghidra 12.2 can omit jump-table flow references and emit incorrect decompiler output for clang -O0 x86-64 switches whose case labels start above zero. Upstream issue https://github.com/NationalSecurityAgency/ghidra/issues/9996 is closed by c93917a622211349998f641de54cfdbe0e0e5bee, milestone 12.2.1, which is not yet released. This limitation is recorded for parsed 12.2 releases whose patch is below 12.2.1, including a zero patch and a suffix, and clears on 12.2.1. REA's verified switch lane compiles with -O2 and does not cover this shape.; Known provider defect ghidra-10154 (jump-table-unrecovered-function-truncated): Ghidra 12.2 leaves an aarch64 switch unrecovered when it is a byte-offset bounded by and-0xff. The function body stops at the indirect branch. Upstream issue https://github.com/NationalSecurityAgency/ghidra/issues/10154 is open and names a Swift -O swift-enum switch; it has no fix commit and no milestone. REA reproduced the unrecovered jump table on the exact 12.2 build with an AArch64 ELF object of that instruction shape. A compare-bounded byte table still recovers. This record stays on every admitted build until a release is known to clear it.; Pseudocode is Ghidra decompiler output, not original source and not text-equivalent to Hopper output.; External functions and functions without an analyzable body return null; other decompiler failures remain explicit.
// pseudocode: provider-specific; not original source


undefined4 * __cdecl FUN_0040ed00(int param_1,int param_2)

{
  undefined4 *puVar1;
  int iVar2;
  uint uVar3;
  undefined4 *puVar4;
  undefined4 *puVar5;
  undefined4 *puVar6;
  undefined4 *puVar7;
  uint uVar8;
  uint *puVar9;
  int iVar10;
  uint uVar11;
  uint *local_2c;
  int local_24;
  
  if (*(int *)(param_1 + 0x10) < *(int *)(param_2 + 0x10)) {
    iVar10 = param_1;
  }
  else {
    iVar10 = param_2;
    param_2 = param_1;
  }
  puVar4 = (undefined4 *)FUN_0040b7a0(*(int *)(param_2 + 4));
  local_24 = *(int *)(param_2 + 0x10);
  puVar4[4] = local_24;
  iVar2 = *(int *)(iVar10 + 0x10);
  uVar11 = 0;
  puVar5 = puVar4 + 5;
  puVar1 = puVar5 + iVar2;
  puVar6 = puVar5;
  puVar9 = (uint *)(param_2 + 0x14);
  local_2c = (uint *)(iVar10 + 0x14);
  do {
    uVar8 = *puVar9;
    puVar7 = puVar6 + 1;
    puVar9 = puVar9 + 1;
    uVar3 = *local_2c;
    uVar11 = (uVar3 & 0xffff) + (uVar8 & 0xffff) + uVar11;
    *(short *)puVar6 = (short)uVar11;
    uVar11 = (uVar3 >> 0x10) + (uVar8 >> 0x10) + (uVar11 >> 0x10);
    *(short *)((int)puVar6 + 2) = (short)uVar11;
    uVar11 = uVar11 >> 0x10;
    puVar6 = puVar7;
    local_2c = local_2c + 1;
  } while (puVar7 < puVar1);
  uVar8 = (int)puVar1 + (-0x15 - (int)puVar4) & 0xfffffffc;
  if (puVar1 < (undefined4 *)((int)puVar4 + 0x15U)) {
    uVar8 = 0;
  }
  puVar6 = (undefined4 *)((int)puVar4 + uVar8 + 0x18);
  if (puVar6 < puVar1 + (local_24 - iVar2)) {
    do {
      uVar8 = *(uint *)((int)puVar6 + ((param_2 + 0x14) - (int)puVar5));
      puVar7 = puVar6 + 1;
      uVar11 = (uVar8 & 0xffff) + uVar11;
      *(short *)puVar6 = (short)uVar11;
      uVar11 = (uVar8 >> 0x10) + (uVar11 >> 0x10);
      *(short *)((int)puVar6 + 2) = (short)uVar11;
      uVar11 = uVar11 >> 0x10;
      puVar6 = puVar7;
    } while (puVar7 < puVar1 + (local_24 - iVar2));
  }
  puVar5 = puVar4;
  if (uVar11 != 0) {
    if (local_24 == puVar4[2]) {
      puVar5 = (undefined4 *)FUN_0040b7a0(puVar4[1] + 1);
      memcpy(puVar5 + 3,puVar4 + 3,puVar4[4] * 4 + 8);
      FUN_0040b890(puVar4);
      local_24 = puVar5[4];
    }
    puVar5[4] = local_24 + 1;
    puVar5[local_24 + 5] = 1;
  }
  return puVar5;
}

