// rea decompile_all
// name: FUN_00402c00
// address: 0x402c00
// body: available
// range: 0x402c00-0x402c51 inclusive
// range: 0x402c58-0x402c62 inclusive
// range: 0x402c68-0x402c72 inclusive
// range: 0x402c78-0x402c7d inclusive
// non_contiguous: true
// provider: Ghidra 12.2 (ghidra)
// analysis_profile: aeca87655413b72cac9c25d3bdcb7fa0c9a10a560db8df8f95afd8affa2e2776
// limitations: Ghidra Program checkpoint mode is enabled (REA_GHIDRA_CHECKPOINT_DIR). Opening the same target/profile automatically restores saved analysis, names, comments and types; no separate save or restore tool is needed. Restored analysis is retained state, not a fresh discovery.; REA saves initial completed analysis and metadata changes on normal close (close_binary in MCP). A failed save retains the live session for close retry. Cancellation or process failure can lose changes after the last successful save; unfinished initial auto-analysis is not resumable.; The live project is a temporary working copy. Checkpoints persist in REA_GHIDRA_CHECKPOINT_DIR; source executables and caller-selected source projects are not modified.; Default-space addresses use lowercase 0x-prefixed hexadecimal; other address spaces use <percent-encoded-space>:0x<hex>.; Restored owned Program /Users/t/.gemini/antigravity/scratch/kartrider-rs/re_evidence/ghidra_cache/c5e5d4f4f298623950e8ad2f5a31cb0c2a2eae1631f1ed8c47025f53941e4242/program-d8b682ea-d515-4964-b0e2-19e54aee4e2c.gzf (SHA-256 3b70dcbebd0b2eab75b823ec14ed257289c19e5a665f7cab22dc1117af74c8bb); auto-analysis was not rerun.; macOS sessions require a matching executable Ghidra native decompiler; REA checks for it but does not build native components or change Gatekeeper quarantine state.; Known provider defect ghidra-9996 (jump-table-flow-references-omitted): Ghidra 12.2 can omit jump-table flow references and emit incorrect decompiler output for clang -O0 x86-64 switches whose case labels start above zero. Upstream issue https://github.com/NationalSecurityAgency/ghidra/issues/9996 is closed by c93917a622211349998f641de54cfdbe0e0e5bee, milestone 12.2.1, which is not yet released. This limitation is recorded for parsed 12.2 releases whose patch is below 12.2.1, including a zero patch and a suffix, and clears on 12.2.1. REA's verified switch lane compiles with -O2 and does not cover this shape.; Known provider defect ghidra-10154 (jump-table-unrecovered-function-truncated): Ghidra 12.2 leaves an aarch64 switch unrecovered when it is a byte-offset bounded by and-0xff. The function body stops at the indirect branch. Upstream issue https://github.com/NationalSecurityAgency/ghidra/issues/10154 is open and names a Swift -O swift-enum switch; it has no fix commit and no milestone. REA reproduced the unrecovered jump table on the exact 12.2 build with an AArch64 ELF object of that instruction shape. A compare-bounded byte table still recovers. This record stays on every admitted build until a release is known to clear it.; Pseudocode is Ghidra decompiler output, not original source and not text-equivalent to Hopper output.; External functions and functions without an analyzable body return null; other decompiler failures remain explicit.
// pseudocode: provider-specific; not original source


void __fastcall FUN_00402c00(undefined4 *param_1,int param_2)

{
  uint uVar1;
  int in_EAX;
  int iVar2;
  byte *pbVar3;
  byte local_14 [4];
  
  pbVar3 = local_14;
  param_1[3] = 0xffffffff;
  uVar1 = param_1[1];
  if (in_EAX == 0) {
    if ((uVar1 & 0x100) == 0) {
      if ((uVar1 & 0x40) == 0) goto LAB_00402c23;
      local_14[0] = 0x20;
    }
    else {
      local_14[0] = 0x2b;
    }
  }
  else {
    local_14[0] = 0x2d;
  }
  pbVar3 = local_14 + 1;
LAB_00402c23:
  iVar2 = 0;
  do {
    pbVar3[iVar2] = *(byte *)(param_2 + iVar2) & 0xdf | (byte)uVar1 & 0x20;
    iVar2 = iVar2 + 1;
  } while (iVar2 != 3);
  FUN_00402a20(param_1,(int)(pbVar3 + (3 - (int)local_14)));
  return;
}

