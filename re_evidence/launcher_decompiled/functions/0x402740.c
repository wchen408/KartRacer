// rea decompile_all
// name: FUN_00402740
// address: 0x402740
// body: available
// range: 0x402740-0x40277d inclusive
// range: 0x402780-0x4027dd inclusive
// range: 0x4027e0-0x4027f0 inclusive
// range: 0x4027f8-0x402807 inclusive
// range: 0x402810-0x402828 inclusive
// non_contiguous: true
// provider: Ghidra 12.2 (ghidra)
// analysis_profile: aeca87655413b72cac9c25d3bdcb7fa0c9a10a560db8df8f95afd8affa2e2776
// limitations: Ghidra Program checkpoint mode is enabled (REA_GHIDRA_CHECKPOINT_DIR). Opening the same target/profile automatically restores saved analysis, names, comments and types; no separate save or restore tool is needed. Restored analysis is retained state, not a fresh discovery.; REA saves initial completed analysis and metadata changes on normal close (close_binary in MCP). A failed save retains the live session for close retry. Cancellation or process failure can lose changes after the last successful save; unfinished initial auto-analysis is not resumable.; The live project is a temporary working copy. Checkpoints persist in REA_GHIDRA_CHECKPOINT_DIR; source executables and caller-selected source projects are not modified.; Default-space addresses use lowercase 0x-prefixed hexadecimal; other address spaces use <percent-encoded-space>:0x<hex>.; Restored owned Program /Users/t/.gemini/antigravity/scratch/kartrider-rs/re_evidence/ghidra_cache/c5e5d4f4f298623950e8ad2f5a31cb0c2a2eae1631f1ed8c47025f53941e4242/program-d8b682ea-d515-4964-b0e2-19e54aee4e2c.gzf (SHA-256 3b70dcbebd0b2eab75b823ec14ed257289c19e5a665f7cab22dc1117af74c8bb); auto-analysis was not rerun.; macOS sessions require a matching executable Ghidra native decompiler; REA checks for it but does not build native components or change Gatekeeper quarantine state.; Known provider defect ghidra-9996 (jump-table-flow-references-omitted): Ghidra 12.2 can omit jump-table flow references and emit incorrect decompiler output for clang -O0 x86-64 switches whose case labels start above zero. Upstream issue https://github.com/NationalSecurityAgency/ghidra/issues/9996 is closed by c93917a622211349998f641de54cfdbe0e0e5bee, milestone 12.2.1, which is not yet released. This limitation is recorded for parsed 12.2 releases whose patch is below 12.2.1, including a zero patch and a suffix, and clears on 12.2.1. REA's verified switch lane compiles with -O2 and does not cover this shape.; Known provider defect ghidra-10154 (jump-table-unrecovered-function-truncated): Ghidra 12.2 leaves an aarch64 switch unrecovered when it is a byte-offset bounded by and-0xff. The function body stops at the indirect branch. Upstream issue https://github.com/NationalSecurityAgency/ghidra/issues/10154 is open and names a Swift -O swift-enum switch; it has no fix commit and no milestone. REA reproduced the unrecovered jump table on the exact 12.2 build with an AArch64 ELF object of that instruction shape. A compare-bounded byte table still recovers. This record stays on every admitted build until a release is known to clear it.; Pseudocode is Ghidra decompiler output, not original source and not text-equivalent to Hopper output.; External functions and functions without an analyzable body return null; other decompiler failures remain explicit.
// pseudocode: provider-specific; not original source


void __fastcall FUN_00402740(uint *param_1,uint param_2,float10 param_3,uint *param_4)

{
  float10 fVar1;
  uint in_EAX;
  uint uVar2;
  int iVar3;
  ushort uStack_38;
  uint local_28;
  int local_24;
  float10 local_20;
  
  local_20 = param_3;
  fVar1 = (float10)0;
  uStack_38 = (ushort)((unkuint10)param_3 >> 0x40);
  if (NAN(param_3)) {
    if (param_3 == fVar1) {
      local_28 = 4;
      iVar3 = 0;
      uVar2 = 0;
      goto LAB_0040279d;
    }
    local_28 = 3;
    iVar3 = 0;
  }
  else if (param_3 != fVar1) {
    if (param_3 == fVar1) {
      local_28 = 2;
      iVar3 = -0x403d;
    }
    else {
      local_28 = 1;
      iVar3 = (int)(short)((uStack_38 & 0x7fff) + 0xbfc2);
    }
  }
  else {
    local_28 = 0;
    iVar3 = 0;
  }
  uVar2 = uStack_38 & 0x8000;
LAB_0040279d:
  *param_4 = uVar2;
  FUN_004099c0((int *)&DAT_00417010,iVar3,(uint *)&local_20,&local_28,in_EAX,param_2,param_1,
               &local_24);
  return;
}

