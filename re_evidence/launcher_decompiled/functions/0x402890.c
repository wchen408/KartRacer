// rea decompile_all
// name: FUN_00402890
// address: 0x402890
// body: available
// range: 0x402890-0x40291c inclusive
// range: 0x402920-0x4029ee inclusive
// range: 0x4029f0-0x402a15 inclusive
// non_contiguous: true
// provider: Ghidra 12.2 (ghidra)
// analysis_profile: aeca87655413b72cac9c25d3bdcb7fa0c9a10a560db8df8f95afd8affa2e2776
// limitations: Ghidra Program checkpoint mode is enabled (REA_GHIDRA_CHECKPOINT_DIR). Opening the same target/profile automatically restores saved analysis, names, comments and types; no separate save or restore tool is needed. Restored analysis is retained state, not a fresh discovery.; REA saves initial completed analysis and metadata changes on normal close (close_binary in MCP). A failed save retains the live session for close retry. Cancellation or process failure can lose changes after the last successful save; unfinished initial auto-analysis is not resumable.; The live project is a temporary working copy. Checkpoints persist in REA_GHIDRA_CHECKPOINT_DIR; source executables and caller-selected source projects are not modified.; Default-space addresses use lowercase 0x-prefixed hexadecimal; other address spaces use <percent-encoded-space>:0x<hex>.; Restored owned Program /Users/t/.gemini/antigravity/scratch/kartrider-rs/re_evidence/ghidra_cache/c5e5d4f4f298623950e8ad2f5a31cb0c2a2eae1631f1ed8c47025f53941e4242/program-d8b682ea-d515-4964-b0e2-19e54aee4e2c.gzf (SHA-256 3b70dcbebd0b2eab75b823ec14ed257289c19e5a665f7cab22dc1117af74c8bb); auto-analysis was not rerun.; macOS sessions require a matching executable Ghidra native decompiler; REA checks for it but does not build native components or change Gatekeeper quarantine state.; Known provider defect ghidra-9996 (jump-table-flow-references-omitted): Ghidra 12.2 can omit jump-table flow references and emit incorrect decompiler output for clang -O0 x86-64 switches whose case labels start above zero. Upstream issue https://github.com/NationalSecurityAgency/ghidra/issues/9996 is closed by c93917a622211349998f641de54cfdbe0e0e5bee, milestone 12.2.1, which is not yet released. This limitation is recorded for parsed 12.2 releases whose patch is below 12.2.1, including a zero patch and a suffix, and clears on 12.2.1. REA's verified switch lane compiles with -O2 and does not cover this shape.; Known provider defect ghidra-10154 (jump-table-unrecovered-function-truncated): Ghidra 12.2 leaves an aarch64 switch unrecovered when it is a byte-offset bounded by and-0xff. The function body stops at the indirect branch. Upstream issue https://github.com/NationalSecurityAgency/ghidra/issues/10154 is open and names a Swift -O swift-enum switch; it has no fix commit and no milestone. REA reproduced the unrecovered jump table on the exact 12.2 build with an AArch64 ELF object of that instruction shape. A compare-bounded byte table still recovers. This record stays on every admitted build until a release is known to clear it.; Pseudocode is Ghidra decompiler output, not original source and not text-equivalent to Hopper output.; External functions and functions without an analyzable body return null; other decompiler failures remain explicit.
// pseudocode: provider-specific; not original source


void __fastcall FUN_00402890(FILE *param_1,int param_2)

{
  WCHAR *in_EAX;
  int iVar1;
  char *pcVar2;
  char *pcVar3;
  FILE *extraout_ECX;
  FILE *pFVar4;
  FILE *extraout_ECX_00;
  FILE *extraout_ECX_01;
  FILE *extraout_ECX_02;
  char *pcVar5;
  char *pcVar6;
  WCHAR *local_30;
  int local_2c;
  int local_28 [2];
  char local_20 [16];
  
  iVar1 = param_1->_flag;
  local_2c = iVar1;
  if (param_2 <= iVar1) {
    local_2c = param_2;
  }
  local_28[0] = 0;
  local_28[1] = 0;
  if (iVar1 < 0) {
    local_2c = param_2;
  }
  if (local_2c < (int)param_1->_base) {
    pcVar3 = param_1->_base + -local_2c;
    if ((param_1->_cnt & 0x400) == 0) {
      param_1->_base = pcVar3 + -1;
      pFVar4 = param_1;
      do {
        FUN_00402830(pFVar4,&param_1->_ptr);
        pcVar3 = param_1->_base;
        param_1->_base = pcVar3 + -1;
        pFVar4 = extraout_ECX_02;
      } while (pcVar3 != (char *)0x0);
      if (local_2c < 1) goto LAB_0040299c;
    }
    else {
      param_1->_base = pcVar3;
      if (local_2c < 1) {
        param_1->_base = param_1->_base + -1;
        pFVar4 = param_1;
        goto LAB_00402990;
      }
    }
  }
  else {
    if (local_2c < 1) {
      param_1->_base = (char *)0xfffffffe;
      return;
    }
    param_1->_base = (char *)0xffffffff;
  }
  local_30 = in_EAX;
  do {
    iVar1 = FUN_00410a40(local_20,*local_30,local_28);
    pFVar4 = extraout_ECX;
    if (iVar1 < 1) break;
    local_30 = local_30 + 1;
    pcVar3 = local_20 + iVar1;
    pcVar5 = local_20;
    do {
      while( true ) {
        pcVar6 = pcVar5 + 1;
        if (((param_1->_cnt & 0x4000U) != 0) ||
           (pcVar2 = param_1[1]._ptr, (int)pcVar2 < param_1[1]._cnt)) break;
LAB_00402929:
        param_1[1]._ptr = pcVar2 + 1;
        pcVar5 = pcVar6;
        if (pcVar6 == pcVar3) goto LAB_0040296a;
      }
      pFVar4 = (FILE *)param_1->_ptr;
      if ((param_1->_cnt & 0x2000U) == 0) {
        *(char *)((int)&pFVar4->_ptr + (int)param_1[1]._ptr) = *pcVar5;
        pcVar2 = param_1[1]._ptr;
        goto LAB_00402929;
      }
      fputc((int)*pcVar5,pFVar4);
      param_1[1]._ptr = param_1[1]._ptr + 1;
      pFVar4 = extraout_ECX_00;
      pcVar5 = pcVar6;
    } while (pcVar6 != pcVar3);
LAB_0040296a:
    local_2c = local_2c + -1;
  } while (local_2c != 0);
  pcVar3 = param_1->_base;
  param_1->_base = pcVar3 + -1;
  if ((int)pcVar3 < 1) {
    return;
  }
LAB_00402990:
  do {
    FUN_00402830(pFVar4,&param_1->_ptr);
    pFVar4 = extraout_ECX_01;
LAB_0040299c:
    pcVar3 = param_1->_base;
    param_1->_base = pcVar3 + -1;
  } while (0 < (int)pcVar3);
  return;
}

