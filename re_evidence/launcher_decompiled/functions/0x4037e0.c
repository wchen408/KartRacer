// rea decompile_all
// name: FUN_004037e0
// address: 0x4037e0
// body: available
// range: 0x4037e0-0x403849 inclusive
// range: 0x403850-0x4038a4 inclusive
// range: 0x4038a8-0x4038bb inclusive
// range: 0x4038c0-0x403906 inclusive
// range: 0x403910-0x403923 inclusive
// range: 0x403928-0x40392d inclusive
// non_contiguous: true
// provider: Ghidra 12.2 (ghidra)
// analysis_profile: aeca87655413b72cac9c25d3bdcb7fa0c9a10a560db8df8f95afd8affa2e2776
// limitations: Ghidra Program checkpoint mode is enabled (REA_GHIDRA_CHECKPOINT_DIR). Opening the same target/profile automatically restores saved analysis, names, comments and types; no separate save or restore tool is needed. Restored analysis is retained state, not a fresh discovery.; REA saves initial completed analysis and metadata changes on normal close (close_binary in MCP). A failed save retains the live session for close retry. Cancellation or process failure can lose changes after the last successful save; unfinished initial auto-analysis is not resumable.; The live project is a temporary working copy. Checkpoints persist in REA_GHIDRA_CHECKPOINT_DIR; source executables and caller-selected source projects are not modified.; Default-space addresses use lowercase 0x-prefixed hexadecimal; other address spaces use <percent-encoded-space>:0x<hex>.; Restored owned Program /Users/t/.gemini/antigravity/scratch/kartrider-rs/re_evidence/ghidra_cache/c5e5d4f4f298623950e8ad2f5a31cb0c2a2eae1631f1ed8c47025f53941e4242/program-d8b682ea-d515-4964-b0e2-19e54aee4e2c.gzf (SHA-256 3b70dcbebd0b2eab75b823ec14ed257289c19e5a665f7cab22dc1117af74c8bb); auto-analysis was not rerun.; macOS sessions require a matching executable Ghidra native decompiler; REA checks for it but does not build native components or change Gatekeeper quarantine state.; Known provider defect ghidra-9996 (jump-table-flow-references-omitted): Ghidra 12.2 can omit jump-table flow references and emit incorrect decompiler output for clang -O0 x86-64 switches whose case labels start above zero. Upstream issue https://github.com/NationalSecurityAgency/ghidra/issues/9996 is closed by c93917a622211349998f641de54cfdbe0e0e5bee, milestone 12.2.1, which is not yet released. This limitation is recorded for parsed 12.2 releases whose patch is below 12.2.1, including a zero patch and a suffix, and clears on 12.2.1. REA's verified switch lane compiles with -O2 and does not cover this shape.; Known provider defect ghidra-10154 (jump-table-unrecovered-function-truncated): Ghidra 12.2 leaves an aarch64 switch unrecovered when it is a byte-offset bounded by and-0xff. The function body stops at the indirect branch. Upstream issue https://github.com/NationalSecurityAgency/ghidra/issues/10154 is open and names a Swift -O swift-enum switch; it has no fix commit and no milestone. REA reproduced the unrecovered jump table on the exact 12.2 build with an AArch64 ELF object of that instruction shape. A compare-bounded byte table still recovers. This record stays on every admitted build until a release is known to clear it.; Pseudocode is Ghidra decompiler output, not original source and not text-equivalent to Hopper output.; External functions and functions without an analyzable body return null; other decompiler failures remain explicit.
// pseudocode: provider-specific; not original source


/* WARNING: Unable to track spacebase fully for stack */

void __fastcall FUN_004037e0(undefined4 param_1)

{
  char *pcVar1;
  int *in_EAX;
  uint uVar2;
  int iVar3;
  lconv *plVar4;
  int iVar5;
  undefined4 extraout_ECX;
  undefined4 extraout_ECX_00;
  undefined4 extraout_EDX;
  int iVar6;
  char *pcVar7;
  char *pcVar8;
  undefined4 uStackY_34;
  WCHAR *in_stack_ffffffd0;
  undefined1 *local_20;
  undefined4 uStack_1c;
  uint local_18 [2];
  
  if (in_EAX[4] == -3) {
    local_18[0] = 0;
    local_18[1] = 0;
    uStackY_34 = 0x4038d3;
    plVar4 = localeconv();
    in_stack_ffffffd0 = (WCHAR *)((int)&uStack_1c + 2);
    uStackY_34 = 0x4038f3;
    iVar5 = FUN_00410a80(in_stack_ffffffd0,(byte *)plVar4->decimal_point,0x10,local_18);
    if (iVar5 < 1) {
      uStack_1c._2_2_ = (short)in_EAX[5];
    }
    else {
      *(short *)(in_EAX + 5) = uStack_1c._2_2_;
    }
    in_EAX[4] = iVar5;
    param_1 = extraout_ECX_00;
  }
  else {
    uStack_1c._2_2_ = (short)in_EAX[5];
  }
  local_20 = (undefined1 *)(local_18 + -6);
  if (uStack_1c._2_2_ == 0) {
    uStackY_34 = 0x4038b4;
    FUN_00402830(param_1,in_EAX);
    return;
  }
  uStackY_34 = 0x403816;
  uVar2 = FUN_004026a0(in_stack_ffffffd0);
  iVar5 = -uVar2;
  local_18[0] = 0;
  pcVar1 = (char *)((int)local_18 + iVar5 + -8);
  local_18[1] = 0;
  *(uint **)((int)local_18 + iVar5 + -0x10) = local_18;
  *(undefined4 *)((int)local_18 + iVar5 + -0x14) = extraout_EDX;
  *(char **)((int)local_18 + iVar5 + -0x18) = pcVar1;
  *(undefined4 *)((int)local_18 + iVar5 + -0x1c) = 0x40383d;
  iVar3 = FUN_00410a40(*(undefined1 **)((int)local_18 + iVar5 + -0x18),
                       *(WCHAR *)((int)local_18 + iVar5 + -0x14),
                       *(int **)((int)local_18 + iVar5 + -0x10));
  if (iVar3 < 1) {
    *(undefined4 *)((int)local_18 + iVar5 + -0x1c) = 0x40391c;
    FUN_00402830(extraout_ECX,in_EAX);
  }
  else {
    pcVar7 = pcVar1;
    do {
      while( true ) {
        pcVar8 = pcVar7 + 1;
        if (((in_EAX[1] & 0x4000U) != 0) || (iVar6 = in_EAX[8], iVar6 < in_EAX[9])) break;
LAB_00403859:
        in_EAX[8] = iVar6 + 1;
        pcVar7 = pcVar8;
        if (pcVar8 == pcVar1 + iVar3) {
          return;
        }
      }
      iVar6 = *in_EAX;
      if ((in_EAX[1] & 0x2000U) == 0) {
        *(char *)(iVar6 + in_EAX[8]) = *pcVar7;
        iVar6 = in_EAX[8];
        goto LAB_00403859;
      }
      *(int *)((int)local_18 + iVar5 + -0x18) = (int)*pcVar7;
      *(int *)((int)local_18 + iVar5 + -0x14) = iVar6;
      *(undefined4 *)((int)local_18 + iVar5 + -0x1c) = 0x40388d;
      fputc(*(int *)((int)local_18 + iVar5 + -0x18),*(FILE **)((int)local_18 + iVar5 + -0x14));
      in_EAX[8] = in_EAX[8] + 1;
      pcVar7 = pcVar8;
    } while (pcVar8 != pcVar1 + iVar3);
  }
  return;
}

