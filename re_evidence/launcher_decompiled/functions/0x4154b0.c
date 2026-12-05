// rea decompile_all
// name: FUN_004154b0
// address: 0x4154b0
// body: available
// range: 0x4154b0-0x415754 inclusive
// range: 0x415758-0x415791 inclusive
// range: 0x415798-0x4157b1 inclusive
// non_contiguous: true
// provider: Ghidra 12.2 (ghidra)
// analysis_profile: aeca87655413b72cac9c25d3bdcb7fa0c9a10a560db8df8f95afd8affa2e2776
// limitations: Ghidra Program checkpoint mode is enabled (REA_GHIDRA_CHECKPOINT_DIR). Opening the same target/profile automatically restores saved analysis, names, comments and types; no separate save or restore tool is needed. Restored analysis is retained state, not a fresh discovery.; REA saves initial completed analysis and metadata changes on normal close (close_binary in MCP). A failed save retains the live session for close retry. Cancellation or process failure can lose changes after the last successful save; unfinished initial auto-analysis is not resumable.; The live project is a temporary working copy. Checkpoints persist in REA_GHIDRA_CHECKPOINT_DIR; source executables and caller-selected source projects are not modified.; Default-space addresses use lowercase 0x-prefixed hexadecimal; other address spaces use <percent-encoded-space>:0x<hex>.; Restored owned Program /Users/t/.gemini/antigravity/scratch/kartrider-rs/re_evidence/ghidra_cache/c5e5d4f4f298623950e8ad2f5a31cb0c2a2eae1631f1ed8c47025f53941e4242/program-d8b682ea-d515-4964-b0e2-19e54aee4e2c.gzf (SHA-256 3b70dcbebd0b2eab75b823ec14ed257289c19e5a665f7cab22dc1117af74c8bb); auto-analysis was not rerun.; macOS sessions require a matching executable Ghidra native decompiler; REA checks for it but does not build native components or change Gatekeeper quarantine state.; Known provider defect ghidra-9996 (jump-table-flow-references-omitted): Ghidra 12.2 can omit jump-table flow references and emit incorrect decompiler output for clang -O0 x86-64 switches whose case labels start above zero. Upstream issue https://github.com/NationalSecurityAgency/ghidra/issues/9996 is closed by c93917a622211349998f641de54cfdbe0e0e5bee, milestone 12.2.1, which is not yet released. This limitation is recorded for parsed 12.2 releases whose patch is below 12.2.1, including a zero patch and a suffix, and clears on 12.2.1. REA's verified switch lane compiles with -O2 and does not cover this shape.; Known provider defect ghidra-10154 (jump-table-unrecovered-function-truncated): Ghidra 12.2 leaves an aarch64 switch unrecovered when it is a byte-offset bounded by and-0xff. The function body stops at the indirect branch. Upstream issue https://github.com/NationalSecurityAgency/ghidra/issues/10154 is open and names a Swift -O swift-enum switch; it has no fix commit and no milestone. REA reproduced the unrecovered jump table on the exact 12.2 build with an AArch64 ELF object of that instruction shape. A compare-bounded byte table still recovers. This record stays on every admitted build until a release is known to clear it.; Pseudocode is Ghidra decompiler output, not original source and not text-equivalent to Hopper output.; External functions and functions without an analyzable body return null; other decompiler failures remain explicit.
// pseudocode: provider-specific; not original source


/* WARNING: Globals starting with '_' overlap smaller symbols at the same address */

void __fastcall FUN_004154b0(int param_1,byte *param_2)

{
  int *in_EAX;
  void *extraout_ECX;
  void *this;
  void *this_00;
  void *this_01;
  void *this_02;
  void *this_03;
  void *this_04;
  void *this_05;
  void *this_06;
  void *this_07;
  void *this_08;
  void *this_09;
  void *this_10;
  void *this_11;
  void *this_12;
  void *this_13;
  void *this_14;
  void *this_15;
  void *this_16;
  void *this_17;
  void *this_18;
  void *this_19;
  void *extraout_ECX_00;
  void *pvVar1;
  void *this_20;
  void *this_21;
  void *this_22;
  void *this_23;
  void *this_24;
  void *this_25;
  void *this_26;
  void *this_27;
  void *extraout_ECX_01;
  void *extraout_ECX_02;
  
  if (param_1 == 0) {
    FUN_00413870((void *)0x0,in_EAX,(uint)*param_2);
    FUN_00413880(in_EAX,param_2[3]);
    FUN_00413860(this_27,in_EAX,0);
    FUN_00413880(in_EAX,param_2[4]);
    pvVar1 = extraout_ECX_01;
  }
  else {
    FUN_00413880(in_EAX,*param_2);
    FUN_00413880(in_EAX,param_2[1]);
    FUN_00413880(in_EAX,param_2[2]);
    FUN_00413880(in_EAX,param_2[3]);
    FUN_00413880(in_EAX,param_2[4]);
    pvVar1 = extraout_ECX;
  }
  FUN_00413860(pvVar1,in_EAX,*(undefined4 *)(param_2 + 8));
  FUN_00413860(this,in_EAX,*(undefined4 *)(param_2 + 0xc));
  FUN_00413860(this_00,in_EAX,DAT_00417800 + *(float *)(param_2 + 0x10));
  FUN_00413860(this_01,in_EAX,DAT_00417804 + *(float *)(param_2 + 0x14));
  FUN_00413860(this_02,in_EAX,DAT_00417808 + *(float *)(param_2 + 0x18));
  FUN_00413860(this_03,in_EAX,DAT_0041780c + *(float *)(param_2 + 0x1c));
  FUN_00413860(this_04,in_EAX,DAT_00417810 + *(float *)(param_2 + 0x20));
  FUN_00413860(this_05,in_EAX,*(undefined4 *)(param_2 + 0x24));
  FUN_00413860(this_06,in_EAX,_DAT_00417814 + *(float *)(param_2 + 0x28));
  FUN_00413860(this_07,in_EAX,*(undefined4 *)(param_2 + 0x2c));
  FUN_00413860(this_08,in_EAX,*(undefined4 *)(param_2 + 0x30));
  FUN_00413860(this_09,in_EAX,*(undefined4 *)(param_2 + 0x34));
  FUN_00413860(this_10,in_EAX,*(undefined4 *)(param_2 + 0x38));
  FUN_00413860(this_11,in_EAX,*(undefined4 *)(param_2 + 0x3c));
  FUN_00413860(this_12,in_EAX,_DAT_00417818 + *(float *)(param_2 + 0x40));
  FUN_00413860(this_13,in_EAX,_DAT_0041781c + *(float *)(param_2 + 0x44));
  FUN_00413860(this_14,in_EAX,*(undefined4 *)(param_2 + 0x48));
  FUN_00413860(this_15,in_EAX,*(undefined4 *)(param_2 + 0x4c));
  FUN_00413860(this_16,in_EAX,_DAT_00417820 + *(float *)(param_2 + 0x50));
  FUN_00413860(this_17,in_EAX,*(undefined4 *)(param_2 + 0x54));
  FUN_00413860(this_18,in_EAX,*(undefined4 *)(param_2 + 0x58));
  if (param_1 == 0) {
    FUN_00413860(this_19,in_EAX,_DAT_00417828 + *(float *)(param_2 + 100));
    pvVar1 = extraout_ECX_02;
  }
  else {
    FUN_00413860(this_19,in_EAX,*(undefined4 *)(param_2 + 0x5c));
    pvVar1 = extraout_ECX_00;
  }
  FUN_00413860(pvVar1,in_EAX,_DAT_00417824 + *(float *)(param_2 + 0x60));
  FUN_00413860(this_20,in_EAX,_DAT_00417828 + *(float *)(param_2 + 100));
  FUN_00413860(this_21,in_EAX,*(undefined4 *)(param_2 + 0x68));
  FUN_00413860(this_22,in_EAX,*(undefined4 *)(param_2 + 0x6c));
  FUN_00413860(this_23,in_EAX,_DAT_0041782c + *(float *)(param_2 + 0x70));
  FUN_00413860(this_24,in_EAX,_DAT_00417830 + *(float *)(param_2 + 0x74));
  FUN_00413860(this_25,in_EAX,*(undefined4 *)(param_2 + 0x78));
  FUN_00413880(in_EAX,param_2[0x7c]);
  FUN_00413860(this_26,in_EAX,*(undefined4 *)(param_2 + 0x80));
  FUN_00413ee0(in_EAX,0);
  return;
}

