// rea decompile_all
// name: FUN_00402c80
// address: 0x402c80
// body: available
// range: 0x402c80-0x402dc6 inclusive
// range: 0x402dd0-0x402e7b inclusive
// range: 0x402e80-0x402ecd inclusive
// range: 0x402ed0-0x402f1d inclusive
// range: 0x402f20-0x402f2b inclusive
// range: 0x402f30-0x402f4b inclusive
// range: 0x402f50-0x402f75 inclusive
// range: 0x402f80-0x402f91 inclusive
// range: 0x402f98-0x402fc9 inclusive
// range: 0x402fd0-0x403013 inclusive
// range: 0x403018-0x403022 inclusive
// range: 0x403028-0x40308b inclusive
// non_contiguous: true
// provider: Ghidra 12.2 (ghidra)
// analysis_profile: aeca87655413b72cac9c25d3bdcb7fa0c9a10a560db8df8f95afd8affa2e2776
// limitations: Ghidra Program checkpoint mode is enabled (REA_GHIDRA_CHECKPOINT_DIR). Opening the same target/profile automatically restores saved analysis, names, comments and types; no separate save or restore tool is needed. Restored analysis is retained state, not a fresh discovery.; REA saves initial completed analysis and metadata changes on normal close (close_binary in MCP). A failed save retains the live session for close retry. Cancellation or process failure can lose changes after the last successful save; unfinished initial auto-analysis is not resumable.; The live project is a temporary working copy. Checkpoints persist in REA_GHIDRA_CHECKPOINT_DIR; source executables and caller-selected source projects are not modified.; Default-space addresses use lowercase 0x-prefixed hexadecimal; other address spaces use <percent-encoded-space>:0x<hex>.; Restored owned Program /Users/t/.gemini/antigravity/scratch/kartrider-rs/re_evidence/ghidra_cache/c5e5d4f4f298623950e8ad2f5a31cb0c2a2eae1631f1ed8c47025f53941e4242/program-d8b682ea-d515-4964-b0e2-19e54aee4e2c.gzf (SHA-256 3b70dcbebd0b2eab75b823ec14ed257289c19e5a665f7cab22dc1117af74c8bb); auto-analysis was not rerun.; macOS sessions require a matching executable Ghidra native decompiler; REA checks for it but does not build native components or change Gatekeeper quarantine state.; Known provider defect ghidra-9996 (jump-table-flow-references-omitted): Ghidra 12.2 can omit jump-table flow references and emit incorrect decompiler output for clang -O0 x86-64 switches whose case labels start above zero. Upstream issue https://github.com/NationalSecurityAgency/ghidra/issues/9996 is closed by c93917a622211349998f641de54cfdbe0e0e5bee, milestone 12.2.1, which is not yet released. This limitation is recorded for parsed 12.2 releases whose patch is below 12.2.1, including a zero patch and a suffix, and clears on 12.2.1. REA's verified switch lane compiles with -O2 and does not cover this shape.; Known provider defect ghidra-10154 (jump-table-unrecovered-function-truncated): Ghidra 12.2 leaves an aarch64 switch unrecovered when it is a byte-offset bounded by and-0xff. The function body stops at the indirect branch. Upstream issue https://github.com/NationalSecurityAgency/ghidra/issues/10154 is open and names a Swift -O swift-enum switch; it has no fix commit and no milestone. REA reproduced the unrecovered jump table on the exact 12.2 build with an AArch64 ELF object of that instruction shape. A compare-bounded byte table still recovers. This record stays on every admitted build until a release is known to clear it.; Pseudocode is Ghidra decompiler output, not original source and not text-equivalent to Hopper output.; External functions and functions without an analyzable body return null; other decompiler failures remain explicit.
// pseudocode: provider-specific; not original source


/* WARNING: Unable to track spacebase fully for stack */

void __fastcall FUN_00402c80(int *param_1,uint param_2)

{
  char cVar1;
  longlong lVar2;
  int iVar3;
  uint uVar4;
  uint in_EAX;
  uint uVar5;
  int iVar6;
  char *pcVar7;
  int iVar8;
  uint extraout_ECX;
  uint extraout_ECX_00;
  uint uVar9;
  char *pcVar10;
  int iStackY_4c;
  undefined4 in_stack_ffffffb8;
  int local_40;
  int local_3c;
  int *local_38;
  undefined4 local_34;
  char *local_30;
  uint local_2c;
  uint local_28;
  uint local_24;
  
  local_3c = param_1[3];
  local_34 = param_1[1];
  local_40 = param_1[2];
  iStackY_4c = 0x402cd9;
  uVar5 = FUN_004026a0(in_stack_ffffffb8);
  iVar3 = -uVar5;
  local_30 = (char *)((int)&local_34 + iVar3 + 3 & 0xfffffff0);
  if ((local_34 & 0x80) == 0) {
LAB_00402cfe:
    local_24 = param_2;
    local_28 = in_EAX;
    if (in_EAX != 0 || param_2 != 0) goto LAB_00402d0e;
    iVar6 = local_3c;
    uVar5 = extraout_ECX;
    pcVar7 = local_30;
    pcVar10 = local_30;
    if (local_3c < 1) goto LAB_00402fa1;
LAB_00402de9:
    pcVar7 = pcVar10 + iVar6;
    if (((int)pcVar7 - (int)pcVar10 & 1U) == 0) goto LAB_00402e00;
    *pcVar10 = '0';
    for (pcVar10 = pcVar10 + 1; pcVar10 != pcVar7; pcVar10 = pcVar10 + 2) {
LAB_00402e00:
      *pcVar10 = '0';
      pcVar10[1] = '0';
    }
LAB_00402e10:
    if (local_30 == pcVar7) {
LAB_00403018:
      *pcVar7 = '0';
      pcVar7 = pcVar7 + 1;
    }
LAB_00402e19:
    if (local_40 < 1) goto LAB_00402e60;
    iVar6 = local_40 - ((int)pcVar7 - (int)local_30);
    param_1[2] = iVar6;
    if (iVar6 < 1) goto LAB_00402e60;
    if ((local_34 & 0x1c0) != 0) {
      param_1[2] = iVar6 + -1;
    }
    if ((local_3c < 0) && ((local_34 & 0x600) == 0x200)) {
      iVar6 = param_1[2];
      pcVar10 = pcVar7 + iVar6;
      param_1[2] = iVar6 + -1;
      if (0 < iVar6) {
        if (((int)pcVar10 - (int)pcVar7 & 1U) == 0) goto LAB_00403070;
        *pcVar7 = '0';
        for (pcVar7 = pcVar7 + 1; pcVar7 != pcVar10; pcVar7 = pcVar7 + 2) {
LAB_00403070:
          *pcVar7 = '0';
          pcVar7[1] = '0';
        }
        param_1[2] = -1;
        pcVar7 = pcVar10;
      }
      goto LAB_00402e60;
    }
  }
  else {
    if (-1 < (int)param_2) {
      param_1[1] = local_34 & 0xffffff7f;
      local_34 = local_34 & 0xffffff7f;
      goto LAB_00402cfe;
    }
    local_28 = -in_EAX;
    local_24 = -(param_2 + (in_EAX != 0));
LAB_00402d0e:
    local_38 = param_1;
    pcVar10 = local_30;
    while( true ) {
      local_2c = local_28 + local_24 + (uint)CARRY4(local_28,local_24);
      local_2c = local_2c -
                 (((uint)((ulonglong)local_2c * 0xcccccccd >> 0x20) & 0xfffffffc) + local_2c / 5);
      uVar4 = local_2c;
      lVar2 = (ulonglong)(local_28 - local_2c) * 0xcccccccd;
      uVar5 = (uint)lVar2;
      pcVar7 = pcVar10 + 1;
      uVar9 = (int)((ulonglong)lVar2 >> 0x20) +
              (local_24 - (local_28 < local_2c)) * -0x33333333 + (local_28 - local_2c) * -0x33333334
      ;
      *pcVar10 = ((byte)lVar2 & 1) * '\x05' + '0' + (char)local_2c;
      if (local_24 == 0 && (uint)(9 < local_28) <= -local_24) break;
      local_28 = uVar5 >> 1 | uVar9 * -0x80000000;
      local_24 = uVar9 >> 1;
      if ((((local_30 == pcVar7) || ((local_34 & 0x1000) == 0)) || ((short)param_1[7] == 0)) ||
         (((int)pcVar7 - (int)local_30 & 0x80000003U) != 3)) {
        pcVar10 = pcVar7;
      }
      else {
        pcVar10[1] = ',';
        pcVar10 = pcVar10 + 2;
      }
    }
    local_2c = uVar4;
    if (0 < local_3c) {
      iVar6 = local_3c - ((int)pcVar7 - (int)local_30);
      pcVar10 = pcVar7;
      if (0 < iVar6) goto LAB_00402de9;
      goto LAB_00402e10;
    }
    if (local_30 != pcVar7) goto LAB_00402e19;
LAB_00402fa1:
    if (local_3c != 0) goto LAB_00403018;
    if (local_40 < 1) goto LAB_00402e60;
    if ((local_34 & 0x1c0) != 0) {
      param_1[2] = local_40 + -1;
    }
  }
  if ((local_34 & 0x400) == 0) {
    iVar6 = param_1[2];
    param_1[2] = iVar6 + -1;
    if (0 < iVar6) {
      do {
        *(undefined4 *)((int)&iStackY_4c + iVar3) = 0x402ffc;
        FUN_00402830(uVar5,param_1);
        iVar6 = param_1[2];
        param_1[2] = iVar6 + -1;
        uVar5 = extraout_ECX_00;
      } while (0 < iVar6);
      local_34 = param_1[1];
    }
  }
LAB_00402e60:
  pcVar10 = local_30;
  if ((local_34 & 0x80) == 0) {
    if ((local_34 & 0x100) == 0) {
      if ((local_34 & 0x40) != 0) {
        *pcVar7 = ' ';
        pcVar7 = pcVar7 + 1;
      }
    }
    else {
      *pcVar7 = '+';
      pcVar7 = pcVar7 + 1;
    }
  }
  else {
    *pcVar7 = '-';
    pcVar7 = pcVar7 + 1;
  }
  uVar5 = local_34;
  if (pcVar7 <= local_30) {
LAB_00402ec9:
    iVar6 = param_1[2];
    while( true ) {
      iVar8 = iVar6 + -1;
      param_1[2] = iVar8;
      if (iVar6 < 1) break;
      if (((param_1[1] & 0x4000U) != 0) || (iVar6 = param_1[8], iVar6 < param_1[9])) {
        if ((param_1[1] & 0x2000U) == 0) {
          *(undefined1 *)(*param_1 + param_1[8]) = 0x20;
          iVar6 = param_1[8];
          iVar8 = param_1[2];
        }
        else {
          *(int *)(&stack0xffffffbc + iVar3) = *param_1;
          *(undefined4 *)((int)register0x00000010 + iVar3 + -0x48) = 0x20;
          *(undefined4 *)((int)&iStackY_4c + iVar3) = 0x402f16;
          fputc(*(int *)((int)register0x00000010 + iVar3 + -0x48),
                *(FILE **)(&stack0xffffffbc + iVar3));
          iVar6 = param_1[8];
          iVar8 = param_1[2];
        }
      }
      param_1[8] = iVar6 + 1;
      iVar6 = iVar8;
    }
    return;
  }
  do {
    pcVar7 = pcVar7 + -1;
    if (((uVar5 & 0x4000) == 0) && (iVar6 = param_1[8], param_1[9] <= iVar6)) {
LAB_00402e89:
      param_1[8] = iVar6 + 1;
    }
    else {
      cVar1 = *pcVar7;
      if ((uVar5 & 0x2000) == 0) {
        *(char *)(*param_1 + param_1[8]) = cVar1;
        iVar6 = param_1[8];
        goto LAB_00402e89;
      }
      *(int *)(&stack0xffffffbc + iVar3) = *param_1;
      *(int *)((int)register0x00000010 + iVar3 + -0x48) = (int)cVar1;
      *(undefined4 *)((int)&iStackY_4c + iVar3) = 0x402ebc;
      fputc(*(int *)((int)register0x00000010 + iVar3 + -0x48),*(FILE **)(&stack0xffffffbc + iVar3));
      param_1[8] = param_1[8] + 1;
    }
    if (pcVar10 == pcVar7) goto LAB_00402ec9;
    uVar5 = param_1[1];
  } while( true );
}

