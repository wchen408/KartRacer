// rea decompile_all
// name: FUN_00403930
// address: 0x403930
// body: available
// range: 0x403930-0x4039a5 inclusive
// range: 0x4039b0-0x403a79 inclusive
// range: 0x403a80-0x403abc inclusive
// range: 0x403ac0-0x403ada inclusive
// range: 0x403ae0-0x403ae8 inclusive
// range: 0x403af0-0x403b1e inclusive
// range: 0x403b20-0x403bc0 inclusive
// range: 0x403bc8-0x403c25 inclusive
// range: 0x403c30-0x403c40 inclusive
// range: 0x403c48-0x403c6d inclusive
// range: 0x403c70-0x403c83 inclusive
// range: 0x403c88-0x403ca0 inclusive
// range: 0x403ca8-0x403cc7 inclusive
// range: 0x403cd0-0x403cfb inclusive
// range: 0x403d00-0x403d12 inclusive
// range: 0x403d18-0x403d30 inclusive
// range: 0x403d38-0x403d68 inclusive
// non_contiguous: true
// provider: Ghidra 12.2 (ghidra)
// analysis_profile: aeca87655413b72cac9c25d3bdcb7fa0c9a10a560db8df8f95afd8affa2e2776
// limitations: Ghidra Program checkpoint mode is enabled (REA_GHIDRA_CHECKPOINT_DIR). Opening the same target/profile automatically restores saved analysis, names, comments and types; no separate save or restore tool is needed. Restored analysis is retained state, not a fresh discovery.; REA saves initial completed analysis and metadata changes on normal close (close_binary in MCP). A failed save retains the live session for close retry. Cancellation or process failure can lose changes after the last successful save; unfinished initial auto-analysis is not resumable.; The live project is a temporary working copy. Checkpoints persist in REA_GHIDRA_CHECKPOINT_DIR; source executables and caller-selected source projects are not modified.; Default-space addresses use lowercase 0x-prefixed hexadecimal; other address spaces use <percent-encoded-space>:0x<hex>.; Restored owned Program /Users/t/.gemini/antigravity/scratch/kartrider-rs/re_evidence/ghidra_cache/c5e5d4f4f298623950e8ad2f5a31cb0c2a2eae1631f1ed8c47025f53941e4242/program-d8b682ea-d515-4964-b0e2-19e54aee4e2c.gzf (SHA-256 3b70dcbebd0b2eab75b823ec14ed257289c19e5a665f7cab22dc1117af74c8bb); auto-analysis was not rerun.; macOS sessions require a matching executable Ghidra native decompiler; REA checks for it but does not build native components or change Gatekeeper quarantine state.; Known provider defect ghidra-9996 (jump-table-flow-references-omitted): Ghidra 12.2 can omit jump-table flow references and emit incorrect decompiler output for clang -O0 x86-64 switches whose case labels start above zero. Upstream issue https://github.com/NationalSecurityAgency/ghidra/issues/9996 is closed by c93917a622211349998f641de54cfdbe0e0e5bee, milestone 12.2.1, which is not yet released. This limitation is recorded for parsed 12.2 releases whose patch is below 12.2.1, including a zero patch and a suffix, and clears on 12.2.1. REA's verified switch lane compiles with -O2 and does not cover this shape.; Known provider defect ghidra-10154 (jump-table-unrecovered-function-truncated): Ghidra 12.2 leaves an aarch64 switch unrecovered when it is a byte-offset bounded by and-0xff. The function body stops at the indirect branch. Upstream issue https://github.com/NationalSecurityAgency/ghidra/issues/10154 is open and names a Swift -O swift-enum switch; it has no fix commit and no milestone. REA reproduced the unrecovered jump table on the exact 12.2 build with an AArch64 ELF object of that instruction shape. A compare-bounded byte table still recovers. This record stays on every admitted build until a release is known to clear it.; Pseudocode is Ghidra decompiler output, not original source and not text-equivalent to Hopper output.; External functions and functions without an analyzable body return null; other decompiler failures remain explicit.
// pseudocode: provider-specific; not original source


void __fastcall FUN_00403930(int param_1,char *param_2,FILE *param_3)

{
  char *pcVar1;
  int in_EAX;
  int iVar2;
  char *extraout_ECX;
  undefined4 extraout_ECX_00;
  char *pcVar3;
  char *extraout_ECX_01;
  char *extraout_ECX_02;
  undefined4 extraout_ECX_03;
  undefined4 uVar4;
  undefined4 extraout_ECX_04;
  char *extraout_ECX_05;
  char *extraout_ECX_06;
  undefined4 extraout_ECX_07;
  uint uVar5;
  char *local_14;
  
  pcVar3 = param_3->_base;
  if (param_1 < 1) {
    if (0 < (int)pcVar3) {
      iVar2 = param_3->_flag;
      pcVar3 = pcVar3 + -1;
      if ((int)pcVar3 <= iVar2) goto LAB_00403c95;
      local_14 = pcVar3 + -iVar2;
      if (iVar2 < 1) goto LAB_00403cd0;
      local_14 = local_14 + -1;
      param_3->_base = local_14;
      goto LAB_00403b50;
    }
    if ((pcVar3 != (char *)0x0) || (pcVar3 = (char *)param_3->_flag, -1 < (int)pcVar3)) {
LAB_00403c95:
      param_3->_base = (char *)0xffffffff;
      goto joined_r0x00403b9b;
    }
    if ((param_3->_cnt & 0x800) != 0) {
      local_14 = (char *)~(uint)pcVar3;
      param_3->_base = local_14;
      goto LAB_00403b50;
    }
    local_14 = (char *)-(int)pcVar3;
    param_3->_base = local_14;
LAB_00403b58:
    if (in_EAX != 0) {
      param_3->_base = local_14 + -1;
      if ((local_14 + -1 != (char *)0x0) && ((param_3->_cnt & 0x600) == 0)) {
LAB_00403cc0:
        local_14 = local_14 + -2;
LAB_00403b7a:
        param_3->_base = local_14;
        do {
          FUN_00402830(local_14,&param_3->_ptr);
          pcVar1 = param_3->_base;
          param_3->_base = pcVar1 + -1;
          local_14 = extraout_ECX_01;
          pcVar3 = extraout_ECX_01;
        } while (0 < (int)pcVar1);
        goto joined_r0x00403b9b;
      }
      goto LAB_00403bb0;
    }
    uVar5 = param_3->_cnt;
    if ((uVar5 & 0x1c0) != 0) {
      param_3->_base = local_14 + -1;
      if ((local_14 + -1 != (char *)0x0) && ((uVar5 & 0x600) == 0)) goto LAB_00403cc0;
      goto LAB_004039db;
    }
    if ((uVar5 & 0x600) == 0) {
      local_14 = local_14 + -1;
      goto LAB_00403b7a;
    }
  }
  else {
    if ((int)pcVar3 < param_1) {
      param_3->_base = (char *)0xffffffff;
      if (((param_3->_cnt & 0x1000) != 0) && (*(short *)&param_3->_tmpfname != 0)) {
        local_14 = (char *)0xffffffff;
        uVar5 = (param_1 + 2U) / 3;
        pcVar3 = (char *)0xaaaaaaab;
        if (uVar5 != 1) goto LAB_0040399c;
      }
    }
    else {
      iVar2 = param_3->_flag;
      if (iVar2 < (int)pcVar3 - param_1) {
        local_14 = (char *)(((int)pcVar3 - param_1) - iVar2);
        if (0 < iVar2) {
          local_14 = local_14 + -1;
          uVar5 = param_3->_cnt;
          param_3->_base = local_14;
          goto LAB_00403970;
        }
LAB_00403cd0:
        uVar5 = param_3->_cnt;
        param_3->_base = local_14;
        if ((uVar5 & 0x800) != 0) {
          local_14 = local_14 + -1;
          param_3->_base = local_14;
          if (param_1 < 1) goto LAB_00403b50;
          goto LAB_00403970;
        }
        if (((param_1 < 1) || ((uVar5 & 0x1000) == 0)) || (*(short *)&param_3->_tmpfname == 0))
        goto LAB_00403b58;
      }
      else {
        param_3->_base = (char *)0xffffffff;
        uVar5 = param_3->_cnt;
        local_14 = (char *)0xffffffff;
LAB_00403970:
        if (((uVar5 & 0x1000) == 0) || (*(short *)&param_3->_tmpfname == 0)) goto LAB_00403b50;
      }
      uVar5 = (param_1 + 2U) / 3;
      if (uVar5 != 1) {
LAB_0040399c:
        iVar2 = (uVar5 - 1) - (int)local_14;
        do {
          pcVar3 = local_14;
          if ((int)local_14 < 1) goto joined_r0x00403b9b;
          local_14 = local_14 + -1;
          param_3->_base = local_14;
        } while (local_14 + iVar2 != (char *)0x0);
      }
LAB_00403b50:
      pcVar3 = local_14;
      if (0 < (int)local_14) goto LAB_00403b58;
    }
joined_r0x00403b9b:
    local_14 = pcVar3;
    if (in_EAX == 0) {
      uVar5 = param_3->_cnt;
LAB_004039db:
      if ((uVar5 & 0x100) == 0) {
        if ((uVar5 & 0x40) != 0) {
          FUN_00402830(local_14,&param_3->_ptr);
          local_14 = extraout_ECX;
        }
      }
      else {
        FUN_00402830(local_14,&param_3->_ptr);
        local_14 = extraout_ECX_05;
      }
    }
    else {
LAB_00403bb0:
      FUN_00402830(local_14,&param_3->_ptr);
      local_14 = extraout_ECX_02;
    }
  }
  if ((0 < (int)param_3->_base) && ((param_3->_cnt & 0x600U) == 0x200)) {
    param_3->_base = param_3->_base + -1;
    do {
      FUN_00402830(local_14,&param_3->_ptr);
      pcVar3 = param_3->_base;
      param_3->_base = pcVar3 + -1;
      local_14 = extraout_ECX_06;
    } while (0 < (int)pcVar3);
  }
  if (param_1 < 1) {
    FUN_00402830(local_14,&param_3->_ptr);
    iVar2 = param_3->_flag;
    if ((iVar2 < 1) && ((param_3->_cnt & 0x800) == 0)) {
      if (param_1 == 0) goto LAB_00403acd;
      uVar4 = extraout_ECX_03;
    }
    else {
      FUN_004037e0(extraout_ECX_03);
      if (param_1 == 0) goto LAB_00403b0a;
      iVar2 = param_3->_flag;
      uVar4 = extraout_ECX_07;
    }
    param_3->_flag = iVar2 + param_1;
    do {
      FUN_00402830(uVar4,&param_3->_ptr);
      param_1 = param_1 + 1;
      uVar4 = extraout_ECX_04;
    } while (param_1 != 0);
  }
  else {
    while( true ) {
      if (*param_2 != '\0') {
        param_2 = param_2 + 1;
      }
      FUN_00402830(0x30,&param_3->_ptr);
      param_1 = param_1 + -1;
      if (param_1 == 0) break;
      if ((((param_3->_cnt & 0x1000) != 0) && (*(short *)&param_3->_tmpfname != 0)) &&
         ((uint)(param_1 * -0x55555555) < 0x55555556)) {
        FUN_00402890(param_3,1);
      }
    }
    iVar2 = param_3->_flag;
    if ((iVar2 < 1) && ((param_3->_cnt & 0x800) == 0)) {
LAB_00403acd:
      param_3->_flag = iVar2 + -1;
      return;
    }
    FUN_004037e0(extraout_ECX_00);
  }
LAB_00403b0a:
  while (iVar2 = param_3->_flag, param_3->_flag = iVar2 + -1, 0 < iVar2) {
    if (*param_2 != '\0') {
      param_2 = param_2 + 1;
    }
    FUN_00402830(0x30,&param_3->_ptr);
  }
  return;
}

