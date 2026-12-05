// rea decompile_all
// name: FUN_00404130
// address: 0x404130
// body: available
// range: 0x404130-0x4041a3 inclusive
// range: 0x4041a8-0x4041fc inclusive
// range: 0x404200-0x404275 inclusive
// range: 0x404280-0x40431c inclusive
// range: 0x404320-0x4044c2 inclusive
// range: 0x4044c8-0x4044f7 inclusive
// range: 0x404500-0x40454c inclusive
// range: 0x404550-0x404558 inclusive
// range: 0x404560-0x404574 inclusive
// range: 0x404578-0x404588 inclusive
// range: 0x404590-0x40459b inclusive
// range: 0x4045a0-0x4045b0 inclusive
// range: 0x4045b8-0x4045e7 inclusive
// range: 0x4045f0-0x404604 inclusive
// range: 0x404608-0x404617 inclusive
// range: 0x404620-0x404630 inclusive
// range: 0x404638-0x404656 inclusive
// range: 0x404660-0x4046a2 inclusive
// non_contiguous: true
// provider: Ghidra 12.2 (ghidra)
// analysis_profile: aeca87655413b72cac9c25d3bdcb7fa0c9a10a560db8df8f95afd8affa2e2776
// limitations: Ghidra Program checkpoint mode is enabled (REA_GHIDRA_CHECKPOINT_DIR). Opening the same target/profile automatically restores saved analysis, names, comments and types; no separate save or restore tool is needed. Restored analysis is retained state, not a fresh discovery.; REA saves initial completed analysis and metadata changes on normal close (close_binary in MCP). A failed save retains the live session for close retry. Cancellation or process failure can lose changes after the last successful save; unfinished initial auto-analysis is not resumable.; The live project is a temporary working copy. Checkpoints persist in REA_GHIDRA_CHECKPOINT_DIR; source executables and caller-selected source projects are not modified.; Default-space addresses use lowercase 0x-prefixed hexadecimal; other address spaces use <percent-encoded-space>:0x<hex>.; Ghidra Listing reports a terminal call at 0x404548 to 0x402c80 FUN_00402c80 (external=false, thunk=false, hasNoReturn=false); fallthrough is excluded by Ghidra's flow model. The reason for the terminal flow is not established by this observation.; Restored owned Program /Users/t/.gemini/antigravity/scratch/kartrider-rs/re_evidence/ghidra_cache/c5e5d4f4f298623950e8ad2f5a31cb0c2a2eae1631f1ed8c47025f53941e4242/program-d8b682ea-d515-4964-b0e2-19e54aee4e2c.gzf (SHA-256 3b70dcbebd0b2eab75b823ec14ed257289c19e5a665f7cab22dc1117af74c8bb); auto-analysis was not rerun.; macOS sessions require a matching executable Ghidra native decompiler; REA checks for it but does not build native components or change Gatekeeper quarantine state.; Known provider defect ghidra-9996 (jump-table-flow-references-omitted): Ghidra 12.2 can omit jump-table flow references and emit incorrect decompiler output for clang -O0 x86-64 switches whose case labels start above zero. Upstream issue https://github.com/NationalSecurityAgency/ghidra/issues/9996 is closed by c93917a622211349998f641de54cfdbe0e0e5bee, milestone 12.2.1, which is not yet released. This limitation is recorded for parsed 12.2 releases whose patch is below 12.2.1, including a zero patch and a suffix, and clears on 12.2.1. REA's verified switch lane compiles with -O2 and does not cover this shape.; Known provider defect ghidra-10154 (jump-table-unrecovered-function-truncated): Ghidra 12.2 leaves an aarch64 switch unrecovered when it is a byte-offset bounded by and-0xff. The function body stops at the indirect branch. Upstream issue https://github.com/NationalSecurityAgency/ghidra/issues/10154 is open and names a Swift -O swift-enum switch; it has no fix commit and no milestone. REA reproduced the unrecovered jump table on the exact 12.2 build with an AArch64 ELF object of that instruction shape. A compare-bounded byte table still recovers. This record stays on every admitted build until a release is known to clear it.; Pseudocode is Ghidra decompiler output, not original source and not text-equivalent to Hopper output.; External functions and functions without an analyzable body return null; other decompiler failures remain explicit.
// pseudocode: provider-specific; not original source


void __fastcall FUN_00404130(short param_1,uint param_2,FILE *param_3)

{
  char *pcVar1;
  char cVar2;
  byte bVar3;
  short sVar4;
  uint in_EAX;
  uint uVar5;
  uint uVar6;
  int iVar7;
  byte bVar8;
  uint uVar9;
  uint uVar10;
  byte *extraout_ECX;
  undefined4 extraout_ECX_00;
  undefined4 extraout_ECX_01;
  undefined4 extraout_ECX_02;
  undefined4 uVar11;
  undefined4 extraout_ECX_03;
  undefined4 extraout_ECX_04;
  undefined4 extraout_ECX_05;
  undefined4 extraout_ECX_06;
  byte *extraout_ECX_07;
  byte *extraout_ECX_08;
  byte *extraout_ECX_09;
  byte *pbVar12;
  byte *pbVar13;
  byte *pbVar14;
  byte *local_48;
  uint local_44;
  int local_40;
  short local_3c;
  uint local_34;
  byte local_28;
  byte local_27 [23];
  
  pbVar13 = (byte *)param_3->_flag;
  if ((in_EAX == 0 && param_2 == 0) && (param_1 == 0)) {
    if (pbVar13 < (byte *)0xf) {
      uVar9 = (0xe - (int)pbVar13) * 4;
      bVar8 = (byte)uVar9;
      bVar3 = bVar8 & 0x1f;
      uVar10 = 4 << (bVar8 & 0x1f);
      local_34 = 0;
      uVar6 = uVar10;
      uVar5 = 0 << bVar3 | 4U >> 0x20 - bVar3;
      if ((uVar9 & 0x20) != 0) {
        uVar6 = 0;
        uVar5 = uVar10;
      }
      sVar4 = 0;
LAB_004042c2:
      uVar5 = uVar5 * 2 + (uint)CARRY4(uVar6,uVar6);
      pbVar12 = (byte *)((0xf - (int)pbVar13) * 4);
      bVar3 = (byte)pbVar12 & 0x1f;
      uVar10 = uVar5 >> ((byte)pbVar12 & 0x1f);
      param_2 = uVar10;
      in_EAX = uVar6 * 2 >> bVar3 | uVar5 << 0x20 - bVar3;
      if (((uint)pbVar12 & 0x20) != 0) {
        param_2 = 0;
        in_EAX = uVar10;
      }
      if ((in_EAX == 0 && param_2 == 0) && (pbVar13 == (byte *)0x0)) goto LAB_004042f4;
      goto LAB_0040426b;
    }
    if (0 < (int)pbVar13) {
      in_EAX = 0;
      param_2 = 0;
      local_34 = 0;
      sVar4 = 0;
      goto LAB_00404186;
    }
    local_44 = param_3->_cnt;
    local_34 = 0;
    sVar4 = 0;
LAB_00404302:
    local_48 = &local_28;
    if ((local_44 & 0x800) != 0) goto LAB_0040430c;
  }
  else {
    sVar4 = param_1 + -3;
    if (pbVar13 < (byte *)0xf) {
      uVar9 = (0xe - (int)pbVar13) * 4;
      bVar8 = (byte)uVar9;
      bVar3 = bVar8 & 0x1f;
      uVar6 = 4 << (bVar8 & 0x1f);
      uVar5 = uVar6;
      uVar10 = 0 << bVar3 | 4U >> 0x20 - bVar3;
      if ((uVar9 & 0x20) != 0) {
        uVar5 = 0;
        uVar10 = uVar6;
      }
      uVar9 = in_EAX >> 1 | param_2 << 0x1f;
      uVar6 = uVar5 + uVar9;
      uVar5 = uVar10 + (param_2 >> 1) + (uint)CARRY4(uVar5,uVar9);
      if (-1 < (int)uVar5) {
        local_34 = (int)sVar4 >> 0x1f;
        goto LAB_004042c2;
      }
      sVar4 = param_1 + 1;
      uVar10 = (0xf - (int)pbVar13) * 4;
      bVar8 = (byte)uVar10;
      bVar3 = bVar8 & 0x1f;
      uVar9 = (uVar5 >> 3) >> (bVar8 & 0x1f);
      param_2 = uVar9;
      in_EAX = (uVar6 >> 3 | uVar5 * 0x20000000) >> bVar3 | (uVar5 >> 3) << 0x20 - bVar3;
      if ((uVar10 & 0x20) != 0) {
        param_2 = 0;
        in_EAX = uVar9;
      }
      local_34 = (int)sVar4 >> 0x1f;
LAB_0040426b:
      pbVar12 = pbVar13 + 1;
    }
    else {
      local_34 = (int)sVar4 >> 0x1f;
      if ((!(in_EAX != 0 || param_2 != 0)) && (pbVar12 = pbVar13, (int)pbVar13 < 1)) {
LAB_004042f4:
        pbVar13 = pbVar12;
        local_44 = param_3->_cnt;
        goto LAB_00404302;
      }
LAB_00404186:
      pbVar12 = (byte *)0x10;
    }
    local_44 = param_3->_cnt;
    pbVar14 = &local_28;
    do {
      uVar5 = in_EAX & 0xf;
      cVar2 = (char)uVar5;
      if (pbVar12 == (byte *)0x1) {
        if (((&local_28 < pbVar14) || ((local_44 & 0x800) != 0)) ||
           (pbVar13 = (byte *)param_3->_flag, 0 < (int)pbVar13)) {
          *pbVar14 = 0x2e;
          pbVar14 = pbVar14 + 1;
          goto LAB_004041e9;
        }
        if (uVar5 == 0) {
          if (pbVar13 == (byte *)0x0) {
            *pbVar14 = 0x30;
            pbVar14 = pbVar14 + 1;
          }
          break;
        }
        if (uVar5 < 10) {
          *pbVar14 = cVar2 + 0x30;
          pbVar14 = pbVar14 + 1;
          break;
        }
LAB_004041f2:
        bVar3 = cVar2 + 0x37U | (byte)local_44 & 0x20;
        pbVar13 = pbVar14;
LAB_004041b9:
        *pbVar13 = bVar3;
        pbVar14 = pbVar13 + 1;
      }
      else {
        if (0 < param_3->_flag) {
          param_3->_flag = param_3->_flag + -1;
        }
LAB_004041e9:
        if (uVar5 != 0) {
          if (9 < uVar5) goto LAB_004041f2;
LAB_004041b4:
          bVar3 = cVar2 + 0x30;
          pbVar13 = pbVar14;
          goto LAB_004041b9;
        }
        if ((&local_28 < pbVar14) || (pbVar13 = (byte *)param_3->_flag, -1 < (int)pbVar13))
        goto LAB_004041b4;
      }
      in_EAX = in_EAX >> 4 | param_2 << 0x1c;
      param_2 = param_2 >> 4;
      pbVar12 = pbVar12 + -1;
    } while (pbVar12 != (byte *)0x0);
    local_48 = &local_28;
    if (pbVar14 != local_48) goto LAB_00404371;
    if (param_3->_flag < 1) goto LAB_00404302;
LAB_0040430c:
    local_28 = 0x2e;
    local_48 = local_27;
  }
  *local_48 = 0x30;
  pbVar14 = local_48 + 1;
LAB_00404371:
  local_48 = &local_28;
  pcVar1 = param_3->_base;
  local_40 = 2;
  if (0 < (int)pcVar1) {
    iVar7 = param_3->_flag;
    if (iVar7 < 0) {
      iVar7 = 0;
    }
    pbVar12 = pbVar14 + (((iVar7 - (int)local_48) + 6) - (uint)((local_44 & 0x1c0) == 0));
    iVar7 = (int)sVar4 / 10;
    pbVar13 = pbVar12;
    if (iVar7 != 0) {
      do {
        pbVar13 = pbVar13 + 1;
        iVar7 = iVar7 / 10;
      } while (iVar7 != 0);
      local_3c = (short)pbVar12;
      local_40 = (int)(short)(((short)pbVar13 - local_3c) + 2);
      pbVar12 = pbVar13;
    }
    pbVar13 = (byte *)0x0;
    if ((int)pbVar12 < (int)pcVar1) {
      if ((local_44 & 0x600) == 0) {
        param_3->_base = pcVar1 + -(int)pbVar12 + -1;
        do {
          FUN_00402830(pbVar13,&param_3->_ptr);
          pcVar1 = param_3->_base;
          param_3->_base = pcVar1 + -1;
          pbVar13 = extraout_ECX;
        } while (0 < (int)pcVar1);
        local_44 = param_3->_cnt;
      }
      else {
        param_3->_base = pcVar1 + -(int)pbVar12;
      }
    }
    else {
      param_3->_base = (char *)0xffffffff;
    }
  }
  if ((local_44 & 0x80) == 0) {
    if ((local_44 & 0x100) == 0) {
      if ((local_44 & 0x40) != 0) {
        FUN_00402830(pbVar13,&param_3->_ptr);
        pbVar13 = extraout_ECX_09;
      }
    }
    else {
      FUN_00402830(pbVar13,&param_3->_ptr);
      pbVar13 = extraout_ECX_08;
    }
  }
  else {
    FUN_00402830(pbVar13,&param_3->_ptr);
    pbVar13 = extraout_ECX_07;
  }
  FUN_00402830(pbVar13,&param_3->_ptr);
  FUN_00402830(extraout_ECX_00,&param_3->_ptr);
  uVar11 = extraout_ECX_01;
  if ((0 < (int)param_3->_base) && ((param_3->_cnt & 0x200) != 0)) {
    param_3->_base = param_3->_base + -1;
    do {
      FUN_00402830(uVar11,&param_3->_ptr);
      pcVar1 = param_3->_base;
      param_3->_base = pcVar1 + -1;
      uVar11 = extraout_ECX_02;
    } while (0 < (int)pcVar1);
  }
  if (local_48 < pbVar14) {
    do {
      pbVar13 = pbVar14 + -1;
      pbVar14 = pbVar14 + -1;
      if (*pbVar13 == 0x2e) {
        FUN_004037e0(uVar11);
        uVar11 = extraout_ECX_05;
      }
      else if (*pbVar13 == 0x2c) {
        if (*(short *)&param_3->_tmpfname != 0) {
          FUN_00402890(param_3,1);
          uVar11 = extraout_ECX_06;
        }
      }
      else {
        FUN_00402830(uVar11,&param_3->_ptr);
        uVar11 = extraout_ECX_03;
      }
    } while (pbVar14 != local_48);
  }
  while (iVar7 = param_3->_flag, param_3->_flag = iVar7 + -1, 0 < iVar7) {
    FUN_00402830(uVar11,&param_3->_ptr);
    uVar11 = extraout_ECX_04;
  }
  FUN_00402830(uVar11,&param_3->_ptr);
  param_3->_base = param_3->_base + local_40;
  param_3->_cnt = param_3->_cnt | 0x1c0;
  FUN_00402c80((int *)param_3,local_34);
  return;
}

