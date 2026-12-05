// rea decompile_all
// name: FUN_00402a20
// address: 0x402a20
// body: available
// range: 0x402a20-0x402a66 inclusive
// range: 0x402a70-0x402ae6 inclusive
// range: 0x402af0-0x402b38 inclusive
// range: 0x402b40-0x402bae inclusive
// non_contiguous: true
// provider: Ghidra 12.2 (ghidra)
// analysis_profile: aeca87655413b72cac9c25d3bdcb7fa0c9a10a560db8df8f95afd8affa2e2776
// limitations: Ghidra Program checkpoint mode is enabled (REA_GHIDRA_CHECKPOINT_DIR). Opening the same target/profile automatically restores saved analysis, names, comments and types; no separate save or restore tool is needed. Restored analysis is retained state, not a fresh discovery.; REA saves initial completed analysis and metadata changes on normal close (close_binary in MCP). A failed save retains the live session for close retry. Cancellation or process failure can lose changes after the last successful save; unfinished initial auto-analysis is not resumable.; The live project is a temporary working copy. Checkpoints persist in REA_GHIDRA_CHECKPOINT_DIR; source executables and caller-selected source projects are not modified.; Default-space addresses use lowercase 0x-prefixed hexadecimal; other address spaces use <percent-encoded-space>:0x<hex>.; Restored owned Program /Users/t/.gemini/antigravity/scratch/kartrider-rs/re_evidence/ghidra_cache/c5e5d4f4f298623950e8ad2f5a31cb0c2a2eae1631f1ed8c47025f53941e4242/program-d8b682ea-d515-4964-b0e2-19e54aee4e2c.gzf (SHA-256 3b70dcbebd0b2eab75b823ec14ed257289c19e5a665f7cab22dc1117af74c8bb); auto-analysis was not rerun.; macOS sessions require a matching executable Ghidra native decompiler; REA checks for it but does not build native components or change Gatekeeper quarantine state.; Known provider defect ghidra-9996 (jump-table-flow-references-omitted): Ghidra 12.2 can omit jump-table flow references and emit incorrect decompiler output for clang -O0 x86-64 switches whose case labels start above zero. Upstream issue https://github.com/NationalSecurityAgency/ghidra/issues/9996 is closed by c93917a622211349998f641de54cfdbe0e0e5bee, milestone 12.2.1, which is not yet released. This limitation is recorded for parsed 12.2 releases whose patch is below 12.2.1, including a zero patch and a suffix, and clears on 12.2.1. REA's verified switch lane compiles with -O2 and does not cover this shape.; Known provider defect ghidra-10154 (jump-table-unrecovered-function-truncated): Ghidra 12.2 leaves an aarch64 switch unrecovered when it is a byte-offset bounded by and-0xff. The function body stops at the indirect branch. Upstream issue https://github.com/NationalSecurityAgency/ghidra/issues/10154 is open and names a Swift -O swift-enum switch; it has no fix commit and no milestone. REA reproduced the unrecovered jump table on the exact 12.2 build with an AArch64 ELF object of that instruction shape. A compare-bounded byte table still recovers. This record stays on every admitted build until a release is known to clear it.; Pseudocode is Ghidra decompiler output, not original source and not text-equivalent to Hopper output.; External functions and functions without an analyzable body return null; other decompiler failures remain explicit.
// pseudocode: provider-specific; not original source


void __fastcall FUN_00402a20(undefined4 *param_1,int param_2)

{
  char *in_EAX;
  uint uVar1;
  int iVar2;
  undefined4 *puVar3;
  undefined4 *extraout_ECX;
  char *pcVar4;
  int iVar5;
  
  iVar2 = param_1[3];
  iVar5 = iVar2;
  if (param_2 <= iVar2) {
    iVar5 = param_2;
  }
  if (iVar2 < 0) {
    iVar5 = param_2;
  }
  if (iVar5 < (int)param_1[2]) {
    iVar2 = param_1[2] - iVar5;
    uVar1 = param_1[1];
    if ((uVar1 & 0x400) == 0) {
      param_1[2] = iVar2 + -1;
      puVar3 = param_1;
      do {
        FUN_00402830(puVar3,param_1);
        iVar2 = param_1[2];
        param_1[2] = iVar2 + -1;
        puVar3 = extraout_ECX;
      } while (iVar2 != 0);
      if (iVar5 == 0) goto LAB_00402b60;
      uVar1 = param_1[1];
    }
    else {
      param_1[2] = iVar2;
      if (iVar5 == 0) {
        param_1[2] = param_1[2] + -1;
        goto LAB_00402b74;
      }
    }
  }
  else {
    if (iVar5 == 0) {
      param_1[2] = 0xfffffffe;
      return;
    }
    uVar1 = param_1[1];
    param_1[2] = 0xffffffff;
  }
  pcVar4 = in_EAX;
  do {
    if (((uVar1 & 0x4000) == 0) && (iVar2 = param_1[8], (int)param_1[9] <= iVar2)) {
LAB_00402a79:
      param_1[8] = iVar2 + 1;
    }
    else {
      if ((uVar1 & 0x2000) == 0) {
        *(char *)((int)&((FILE *)*param_1)->_ptr + param_1[8]) = *pcVar4;
        iVar2 = param_1[8];
        goto LAB_00402a79;
      }
      fputc((int)*pcVar4,(FILE *)*param_1);
      param_1[8] = param_1[8] + 1;
    }
    if (in_EAX + (iVar5 - (int)(pcVar4 + 1)) == (char *)0x0) {
      iVar2 = param_1[2];
      param_1[2] = iVar2 + -1;
      while (0 < iVar2) {
        uVar1 = param_1[1];
LAB_00402b74:
        if (((uVar1 & 0x4000) != 0) || (iVar2 = param_1[8], iVar2 < (int)param_1[9])) {
          if ((uVar1 & 0x2000) == 0) {
            *(undefined1 *)((int)&((FILE *)*param_1)->_ptr + param_1[8]) = 0x20;
            iVar2 = param_1[8];
          }
          else {
            fputc(0x20,(FILE *)*param_1);
            iVar2 = param_1[8];
          }
        }
        param_1[8] = iVar2 + 1;
LAB_00402b60:
        iVar2 = param_1[2];
        param_1[2] = iVar2 + -1;
      }
      return;
    }
    uVar1 = param_1[1];
    pcVar4 = pcVar4 + 1;
  } while( true );
}

