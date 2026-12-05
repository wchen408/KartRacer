// rea decompile_all
// name: FUN_00403fc0
// address: 0x403fc0
// body: available
// range: 0x403fc0-0x40403b inclusive
// range: 0x404040-0x404067 inclusive
// range: 0x404070-0x404097 inclusive
// range: 0x4040a0-0x4040b0 inclusive
// range: 0x4040b8-0x4040c8 inclusive
// range: 0x4040d0-0x4040e9 inclusive
// range: 0x4040f0-0x404103 inclusive
// range: 0x404108-0x404122 inclusive
// non_contiguous: true
// provider: Ghidra 12.2 (ghidra)
// analysis_profile: aeca87655413b72cac9c25d3bdcb7fa0c9a10a560db8df8f95afd8affa2e2776
// limitations: Ghidra Program checkpoint mode is enabled (REA_GHIDRA_CHECKPOINT_DIR). Opening the same target/profile automatically restores saved analysis, names, comments and types; no separate save or restore tool is needed. Restored analysis is retained state, not a fresh discovery.; REA saves initial completed analysis and metadata changes on normal close (close_binary in MCP). A failed save retains the live session for close retry. Cancellation or process failure can lose changes after the last successful save; unfinished initial auto-analysis is not resumable.; The live project is a temporary working copy. Checkpoints persist in REA_GHIDRA_CHECKPOINT_DIR; source executables and caller-selected source projects are not modified.; Default-space addresses use lowercase 0x-prefixed hexadecimal; other address spaces use <percent-encoded-space>:0x<hex>.; Restored owned Program /Users/t/.gemini/antigravity/scratch/kartrider-rs/re_evidence/ghidra_cache/c5e5d4f4f298623950e8ad2f5a31cb0c2a2eae1631f1ed8c47025f53941e4242/program-d8b682ea-d515-4964-b0e2-19e54aee4e2c.gzf (SHA-256 3b70dcbebd0b2eab75b823ec14ed257289c19e5a665f7cab22dc1117af74c8bb); auto-analysis was not rerun.; macOS sessions require a matching executable Ghidra native decompiler; REA checks for it but does not build native components or change Gatekeeper quarantine state.; Known provider defect ghidra-9996 (jump-table-flow-references-omitted): Ghidra 12.2 can omit jump-table flow references and emit incorrect decompiler output for clang -O0 x86-64 switches whose case labels start above zero. Upstream issue https://github.com/NationalSecurityAgency/ghidra/issues/9996 is closed by c93917a622211349998f641de54cfdbe0e0e5bee, milestone 12.2.1, which is not yet released. This limitation is recorded for parsed 12.2 releases whose patch is below 12.2.1, including a zero patch and a suffix, and clears on 12.2.1. REA's verified switch lane compiles with -O2 and does not cover this shape.; Known provider defect ghidra-10154 (jump-table-unrecovered-function-truncated): Ghidra 12.2 leaves an aarch64 switch unrecovered when it is a byte-offset bounded by and-0xff. The function body stops at the indirect branch. Upstream issue https://github.com/NationalSecurityAgency/ghidra/issues/10154 is open and names a Swift -O swift-enum switch; it has no fix commit and no milestone. REA reproduced the unrecovered jump table on the exact 12.2 build with an AArch64 ELF object of that instruction shape. A compare-bounded byte table still recovers. This record stays on every admitted build until a release is known to clear it.; Pseudocode is Ghidra decompiler output, not original source and not text-equivalent to Hopper output.; External functions and functions without an analyzable body return null; other decompiler failures remain explicit.
// pseudocode: provider-specific; not original source


void __cdecl FUN_00403fc0(float10 param_1)

{
  char *pcVar1;
  FILE *in_EAX;
  char *_Str;
  int iVar2;
  size_t sVar3;
  undefined4 extraout_ECX;
  undefined4 extraout_ECX_00;
  undefined4 uVar4;
  uint uVar5;
  uint local_14;
  uint local_10;
  
  uVar5 = in_EAX->_flag;
  if ((int)uVar5 < 0) {
    in_EAX->_flag = 6;
    uVar5 = 6;
  }
  else if (uVar5 == 0) {
    in_EAX->_flag = 1;
    uVar5 = 1;
  }
  _Str = (char *)FUN_00402740(&local_10,uVar5,param_1,&local_14);
  if (local_10 == 0xffff8000) {
    FUN_00402c00(&in_EAX->_ptr,(int)_Str);
    FUN_00409790((undefined4 *)_Str);
    return;
  }
  uVar5 = in_EAX->_cnt & 0x800;
  if (((int)local_10 < -3) || (in_EAX->_flag < (int)local_10)) {
    if (uVar5 == 0) {
      sVar3 = strlen(_Str);
    }
    else {
      sVar3 = in_EAX->_flag;
    }
    in_EAX->_flag = sVar3 - 1;
    FUN_00403d70(local_10,_Str,in_EAX);
    FUN_00409790((undefined4 *)_Str);
    return;
  }
  iVar2 = in_EAX->_flag - local_10;
  if (uVar5 == 0) {
    sVar3 = strlen(_Str);
    iVar2 = sVar3 - local_10;
    if (iVar2 < 0) {
      iVar2 = 0;
    }
  }
  in_EAX->_flag = iVar2;
  FUN_00403930(local_10,_Str,in_EAX);
  uVar4 = extraout_ECX;
  while (pcVar1 = in_EAX->_base, in_EAX->_base = pcVar1 + -1, 0 < (int)pcVar1) {
    FUN_00402830(uVar4,&in_EAX->_ptr);
    uVar4 = extraout_ECX_00;
  }
  FUN_00409790((undefined4 *)_Str);
  return;
}

