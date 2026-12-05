// rea decompile_all
// name: FUN_004046b0
// address: 0x4046b0
// body: available
// range: 0x4046b0-0x404745 inclusive
// range: 0x404750-0x4048ae inclusive
// range: 0x4048b0-0x404b99 inclusive
// range: 0x404ba0-0x405399 inclusive
// non_contiguous: true
// provider: Ghidra 12.2 (ghidra)
// analysis_profile: aeca87655413b72cac9c25d3bdcb7fa0c9a10a560db8df8f95afd8affa2e2776
// limitations: Ghidra Program checkpoint mode is enabled (REA_GHIDRA_CHECKPOINT_DIR). Opening the same target/profile automatically restores saved analysis, names, comments and types; no separate save or restore tool is needed. Restored analysis is retained state, not a fresh discovery.; REA saves initial completed analysis and metadata changes on normal close (close_binary in MCP). A failed save retains the live session for close retry. Cancellation or process failure can lose changes after the last successful save; unfinished initial auto-analysis is not resumable.; The live project is a temporary working copy. Checkpoints persist in REA_GHIDRA_CHECKPOINT_DIR; source executables and caller-selected source projects are not modified.; Default-space addresses use lowercase 0x-prefixed hexadecimal; other address spaces use <percent-encoded-space>:0x<hex>.; Restored owned Program /Users/t/.gemini/antigravity/scratch/kartrider-rs/re_evidence/ghidra_cache/c5e5d4f4f298623950e8ad2f5a31cb0c2a2eae1631f1ed8c47025f53941e4242/program-d8b682ea-d515-4964-b0e2-19e54aee4e2c.gzf (SHA-256 3b70dcbebd0b2eab75b823ec14ed257289c19e5a665f7cab22dc1117af74c8bb); auto-analysis was not rerun.; macOS sessions require a matching executable Ghidra native decompiler; REA checks for it but does not build native components or change Gatekeeper quarantine state.; Known provider defect ghidra-9996 (jump-table-flow-references-omitted): Ghidra 12.2 can omit jump-table flow references and emit incorrect decompiler output for clang -O0 x86-64 switches whose case labels start above zero. Upstream issue https://github.com/NationalSecurityAgency/ghidra/issues/9996 is closed by c93917a622211349998f641de54cfdbe0e0e5bee, milestone 12.2.1, which is not yet released. This limitation is recorded for parsed 12.2 releases whose patch is below 12.2.1, including a zero patch and a suffix, and clears on 12.2.1. REA's verified switch lane compiles with -O2 and does not cover this shape.; Known provider defect ghidra-10154 (jump-table-unrecovered-function-truncated): Ghidra 12.2 leaves an aarch64 switch unrecovered when it is a byte-offset bounded by and-0xff. The function body stops at the indirect branch. Upstream issue https://github.com/NationalSecurityAgency/ghidra/issues/10154 is open and names a Swift -O swift-enum switch; it has no fix commit and no milestone. REA reproduced the unrecovered jump table on the exact 12.2 build with an AArch64 ELF object of that instruction shape. A compare-bounded byte table still recovers. This record stays on every admitted build until a release is known to clear it.; Pseudocode is Ghidra decompiler output, not original source and not text-equivalent to Hopper output.; External functions and functions without an analyzable body return null; other decompiler failures remain explicit.
// pseudocode: provider-specific; not original source


int __cdecl FUN_004046b0(uint param_1,FILE *param_2,int param_3,byte *param_4,float10 *param_5)

{
  byte bVar1;
  float10 *pfVar2;
  int iVar3;
  undefined4 uVar4;
  byte bVar5;
  int *piVar6;
  uint uVar7;
  uint uVar8;
  int iVar9;
  size_t sVar10;
  lconv *plVar11;
  ushort uVar12;
  uint uVar13;
  undefined4 extraout_ECX;
  short sVar14;
  byte *pbVar15;
  int iVar16;
  char *pcVar17;
  wchar_t *_Str;
  byte *pbVar18;
  float10 fVar19;
  char **local_a8;
  undefined1 local_a0 [12];
  int local_94;
  int local_90;
  uint uStack_8c;
  ushort uStack_78;
  int local_70;
  uint uStack_6c;
  ushort uStack_58;
  WCHAR local_52;
  uint local_50;
  uint local_4c;
  FILE local_3c;
  int local_1c;
  int local_18;
  undefined4 local_14;
  
  piVar6 = _errno();
  local_3c._charbuf._0_2_ = 0;
  iVar3 = *piVar6;
  local_3c._tmpfname._0_2_ = L'\0';
  local_3c._file = -3;
  local_3c._bufsiz = 0;
  local_3c._ptr = (char *)param_2;
  local_1c = 0;
  local_14 = 0xffffffff;
  uVar7 = param_1 & 0x6000;
  local_18 = param_3;
  uVar8 = (uint)(char)*param_4;
  if (uVar8 == 0) {
    return 0;
  }
  uVar13 = uVar8;
  local_3c._cnt = uVar7;
LAB_0040479a:
  iVar9 = local_1c;
  pbVar18 = param_4 + 1;
  if (uVar8 != 0x25) {
    if (((local_3c._cnt & 0x4000U) != 0) || (local_1c < local_18)) {
      if ((local_3c._cnt & 0x2000U) == 0) {
        *(char *)((int)(char **)local_3c._ptr + local_1c) = (char)uVar13;
      }
      else {
        fputc(uVar8,(FILE *)local_3c._ptr);
      }
    }
LAB_0040477f:
    local_1c = iVar9 + 1;
    param_4 = pbVar18;
    goto LAB_00404789;
  }
  local_3c._flag = -1;
  local_3c._base = (char *)0xffffffff;
  bVar5 = *pbVar18;
  if (bVar5 == 0) {
    return local_1c;
  }
  local_a8 = &local_3c._base;
  local_94 = 0;
  local_a0._0_10_ = (unkuint10)(uint6)local_a0._4_6_ << 0x20;
  pbVar15 = pbVar18;
  local_3c._cnt = uVar7;
LAB_004047e8:
  iVar9 = local_1c;
  bVar1 = bVar5 - 0x20;
  param_4 = pbVar15 + 1;
  iVar16 = (int)(char)bVar5;
  if (0x5a < bVar1) {
switchD_004047f9_caseD_21:
    if (((byte)(bVar5 - 0x30) < 10) && (local_a0._0_4_ != 4)) {
      if (local_a0._0_4_ == 0) {
        local_a0._0_4_ = 1;
      }
      else {
LAB_00405004:
        if (local_a0._0_4_ == 2) {
          local_a0._0_4_ = 3;
        }
      }
      bVar5 = *param_4;
      if (local_a8 != (char **)0x0) {
        pcVar17 = (char *)(iVar16 + -0x30);
        if (-1 < (int)*local_a8) {
          pcVar17 = (char *)(iVar16 + -0x30 + (int)*local_a8 * 10);
        }
        *local_a8 = pcVar17;
      }
      goto LAB_00404890;
    }
LAB_00405349:
    if (((local_3c._cnt & 0x4000U) != 0) || (local_1c < local_18)) {
      if ((local_3c._cnt & 0x2000U) == 0) {
        *(undefined1 *)((int)(char **)local_3c._ptr + local_1c) = 0x25;
      }
      else {
        fputc(0x25,(FILE *)local_3c._ptr);
      }
    }
    goto LAB_0040477f;
  }
  uVar4 = local_a0._0_4_;
  switch((uint)bVar1) {
  case 0:
    bVar5 = pbVar15[1];
    if (local_a0._0_4_ == 0) {
      local_3c._cnt = local_3c._cnt | 0x40;
    }
    break;
  default:
    goto switchD_004047f9_caseD_21;
  case 3:
    bVar5 = pbVar15[1];
    if (local_a0._0_4_ == 0) {
      local_3c._cnt = local_3c._cnt | 0x800;
    }
    break;
  case 5:
    goto switchD_004047f9_caseD_25;
  case 7:
    if (local_a0._0_4_ == 0) {
      local_50 = 0;
      local_4c = 0;
      local_3c._cnt = local_3c._cnt | 0x1000;
      plVar11 = localeconv();
      local_3c._bufsiz = FUN_00410a80(&local_52,(byte *)plVar11->thousands_sep,0x10,&local_50);
      if (0 < local_3c._bufsiz) {
        local_3c._tmpfname._0_2_ = local_52;
      }
    }
    bVar5 = pbVar15[1];
    break;
  case 10:
    bVar5 = pbVar15[1];
    if (local_a8 == (char **)0x0) {
LAB_00404d81:
      local_a0._0_4_ = 4;
    }
    else if ((local_a0[0] & 5) == 0) {
      pcVar17 = *(char **)param_5;
      param_5 = (float10 *)((int)param_5 + 4);
      *local_a8 = pcVar17;
      if ((int)pcVar17 < 0) {
        if (uVar4 == 0) {
          local_3c._cnt = local_3c._cnt | 0x400;
          local_3c._base = (char *)-(int)local_3c._base;
          local_a8 = (char **)0x0;
        }
        else {
          local_3c._flag = -1;
          local_a8 = (char **)0x0;
          local_a0._0_4_ = 2;
        }
      }
      else {
        local_a8 = (char **)0x0;
      }
    }
    else {
      local_a8 = (char **)0x0;
      local_a0._0_4_ = 4;
    }
    break;
  case 0xb:
    bVar5 = pbVar15[1];
    if (local_a0._0_4_ == 0) {
      local_3c._cnt = local_3c._cnt | 0x100;
    }
    break;
  case 0xd:
    bVar5 = pbVar15[1];
    if (local_a0._0_4_ == 0) {
      local_3c._cnt = local_3c._cnt | 0x400;
    }
    break;
  case 0xe:
    bVar5 = pbVar15[1];
    if (1 < (uint)local_a0._0_4_) goto LAB_00404d81;
    local_a8 = (char **)&local_3c._flag;
    local_a0._0_4_ = 2;
    local_3c._flag = 0;
    break;
  case 0x10:
    if (local_a0._0_4_ == 0) {
      local_3c._cnt = local_3c._cnt | 0x200;
      bVar5 = pbVar15[1];
      break;
    }
    if (local_a0._0_4_ != 4) {
      iVar16 = 0x30;
      goto LAB_00405004;
    }
    goto LAB_00405349;
  case 0x21:
    if ((local_3c._cnt & 4U) != 0) goto LAB_00404bbd;
LAB_00404eb1:
    local_a0._0_4_ = (int)param_5 + 8;
    fVar19 = (float10)*(double *)param_5;
    param_5 = (float10 *)local_a0._0_4_;
    if ((ushort)((ushort)NAN(fVar19) << 8 | (ushort)(fVar19 != (float10)0) << 10 |
                (ushort)(fVar19 == (float10)0) << 0xe) == 0x100) {
      FUN_00402c00(&local_3c._ptr,0x419cd2);
    }
    else {
      uStack_78 = (ushort)((unkuint10)fVar19 >> 0x40);
      if ((short)uStack_78 < 0) {
        local_3c._cnt = local_3c._cnt | 0x80;
      }
      if ((ushort)((ushort)NAN(fVar19) << 8 | (ushort)(fVar19 != (float10)0) << 10 |
                  (ushort)(fVar19 == (float10)0) << 0xe) == 0x500) {
        FUN_00402c00(&local_3c._ptr,0x419cd6);
      }
      else {
        local_90 = SUB104(fVar19,0);
        uStack_8c = (uint)((unkuint10)fVar19 >> 0x20);
        uStack_78 = uStack_78 & 0x7fff;
        if (uStack_78 == 0) {
LAB_004050d0:
          if (local_90 != 0 || uStack_8c != 0) {
            uStack_78 = 0xfc05;
          }
        }
        else {
          if (uStack_78 < 0x3c01) {
            uVar12 = 0x3c01 - uStack_78;
            uStack_8c = uStack_8c >> ((byte)uVar12 & 0x1f);
            if ((uVar12 & 0x20) != 0) {
              uStack_8c = 0;
            }
            uStack_78 = uVar12 + uStack_78;
          }
          else if (uStack_78 == 0) goto LAB_004050d0;
          uStack_78 = uStack_78 + 0xc004;
        }
        FUN_00404130(uStack_78,uStack_8c >> 3,&local_3c);
      }
    }
    goto LAB_00404789;
  case 0x22:
  case 0x38:
  case 0x42:
  case 0x4f:
  case 0x55:
  case 0x58:
    local_3c._cnt = local_3c._cnt & 0xfffffeff;
    if (local_94 == 3) {
      uVar8 = *(uint *)((int)param_5 + 4);
      local_50 = *(uint *)param_5;
      param_5 = (float10 *)((int)param_5 + 8);
    }
    else {
      pfVar2 = (float10 *)((int)param_5 + 4);
      if (local_94 == 2) {
        local_50 = *(uint *)param_5;
        uVar8 = 0;
        param_5 = pfVar2;
      }
      else {
        local_50 = *(uint *)param_5;
        if (local_94 == 1) {
          local_50 = local_50 & 0xffff;
          uVar8 = 0;
          param_5 = pfVar2;
        }
        else {
          if (local_94 == 5) {
            local_50 = local_50 & 0xff;
          }
          uVar8 = 0;
          param_5 = pfVar2;
        }
      }
    }
    local_4c = uVar8;
    if (iVar16 == 0x75) goto LAB_00404986;
    FUN_00403090(uVar8,local_50,(int *)&local_3c);
    goto LAB_00404789;
  case 0x23:
    goto LAB_00404fd5;
  case 0x25:
    if ((local_3c._cnt & 4U) != 0) goto LAB_00404ae9;
LAB_00404da9:
    FUN_00403e60((float10)*(double *)param_5);
    param_5 = (float10 *)((int)param_5 + 8);
    goto LAB_00404789;
  case 0x26:
    if ((local_3c._cnt & 4U) == 0) goto LAB_00404fb0;
LAB_00404dfe:
    local_a0._0_10_ = *param_5;
    FUN_00403ef0((float10)local_a0._0_10_);
    param_5 = (float10 *)((int)param_5 + 0xc);
    goto LAB_00404789;
  case 0x27:
    if ((local_3c._cnt & 4U) != 0) goto LAB_00404aa6;
LAB_00404e37:
    FUN_00403fc0((float10)*(double *)param_5);
    param_5 = (float10 *)((int)param_5 + 8);
    goto LAB_00404789;
  case 0x29:
    bVar5 = pbVar15[1];
    if (bVar5 == 0x36) {
      if (pbVar15[2] != 0x34) {
        local_a0._0_4_ = 4;
        param_4 = pbVar15 + 2;
        local_94 = 0;
        iVar16 = 0x36;
        goto switchD_004047f9_caseD_21;
      }
      bVar5 = pbVar15[3];
      local_94 = 3;
      param_4 = pbVar15 + 3;
      local_a0._0_4_ = 4;
    }
    else if (bVar5 == 0x33) {
      if (pbVar15[2] != 0x32) {
        local_a0._0_4_ = 4;
        param_4 = pbVar15 + 2;
        iVar16 = 0x33;
        local_94 = 0;
        goto switchD_004047f9_caseD_21;
      }
      bVar5 = pbVar15[3];
      local_94 = 2;
      param_4 = pbVar15 + 3;
      local_a0._0_4_ = 4;
    }
    else {
      local_94 = 0;
      local_a0._0_4_ = 4;
    }
    break;
  case 0x2c:
    bVar5 = pbVar15[1];
    local_3c._cnt = local_3c._cnt | 4;
    local_a0._0_4_ = 4;
    break;
  case 0x33:
    goto switchD_004047f9_caseD_53;
  case 0x41:
    uVar13 = local_3c._cnt | 0x20;
    uVar8 = local_3c._cnt & 4;
    local_3c._cnt = uVar13;
    if (uVar8 == 0) goto LAB_00404eb1;
LAB_00404bbd:
    fVar19 = *param_5;
    param_5 = (float10 *)((int)param_5 + 0xc);
    if ((ushort)((ushort)NAN(fVar19) << 8 | (ushort)(fVar19 != (float10)0) << 10 |
                (ushort)(fVar19 == (float10)0) << 0xe) == 0x100) {
      FUN_00402c00(&local_3c._ptr,0x419cd2);
    }
    else {
      uStack_58 = (ushort)((unkuint10)fVar19 >> 0x40);
      if ((short)uStack_58 < 0) {
        local_3c._cnt = local_3c._cnt | 0x80;
      }
      if ((ushort)((ushort)NAN(fVar19) << 8 | (ushort)(fVar19 != (float10)0) << 10 |
                  (ushort)(fVar19 == (float10)0) << 0xe) == 0x500) {
        FUN_00402c00(&local_3c._ptr,0x419cd6);
      }
      else {
        local_70 = SUB104(fVar19,0);
        uStack_6c = (uint)((unkuint10)fVar19 >> 0x20);
        if ((uStack_58 & 0x7fff) == 0) {
          sVar14 = 0;
          if (local_70 != 0 || uStack_6c != 0) {
            sVar14 = -0x3ffe;
          }
        }
        else {
          sVar14 = (uStack_58 & 0x7fff) + 0xc001;
        }
        FUN_00404130(sVar14,uStack_6c,&local_3c);
      }
    }
    goto LAB_00404789;
  case 0x43:
    local_3c._flag = -1;
    if (1 < local_94 - 2U) {
      local_50 = CONCAT31(local_50._1_3_,(char)*(undefined4 *)param_5);
      FUN_00402a20(&local_3c._ptr,1);
      param_5 = (float10 *)((int)param_5 + 4);
      goto LAB_00404789;
    }
LAB_00404fd5:
    local_3c._flag = -1;
    sVar10 = 1;
    local_50 = CONCAT22(local_50._2_2_,(short)*(undefined4 *)param_5);
LAB_004049d7:
    FUN_00402890(&local_3c,sVar10);
    goto LAB_004049e2;
  case 0x44:
  case 0x49:
    local_3c._cnt = local_3c._cnt | 0x80;
    if (local_94 == 3) {
      uVar8 = *(uint *)((int)param_5 + 4);
      param_5 = (float10 *)((int)param_5 + 8);
    }
    else {
      pfVar2 = (float10 *)((int)param_5 + 4);
      if (local_94 == 2) {
        uVar8 = *(int *)param_5 >> 0x1f;
        param_5 = pfVar2;
      }
      else {
        iVar9 = *(int *)param_5;
        if (local_94 == 1) {
          uVar8 = (int)(short)iVar9 >> 0x1f;
          param_5 = pfVar2;
        }
        else {
          if (local_94 == 5) {
            iVar9 = (int)(char)iVar9;
          }
          uVar8 = iVar9 >> 0x1f;
          param_5 = pfVar2;
        }
      }
    }
LAB_00404986:
    FUN_00402c80((int *)&local_3c,uVar8);
    goto LAB_00404789;
  case 0x45:
    uVar13 = local_3c._cnt | 0x20;
    uVar8 = local_3c._cnt & 4;
    local_3c._cnt = uVar13;
    if (uVar8 == 0) goto LAB_00404da9;
LAB_00404ae9:
    local_a0._0_10_ = *param_5;
    FUN_00403e60((float10)local_a0._0_10_);
    param_5 = (float10 *)((int)param_5 + 0xc);
    goto LAB_00404789;
  case 0x46:
    uVar13 = local_3c._cnt | 0x20;
    uVar8 = local_3c._cnt & 4;
    local_3c._cnt = uVar13;
    if (uVar8 != 0) goto LAB_00404dfe;
LAB_00404fb0:
    FUN_00403ef0((float10)*(double *)param_5);
    param_5 = (float10 *)((int)param_5 + 8);
    goto LAB_00404789;
  case 0x47:
    uVar13 = local_3c._cnt | 0x20;
    uVar8 = local_3c._cnt & 4;
    local_3c._cnt = uVar13;
    if (uVar8 == 0) goto LAB_00404e37;
LAB_00404aa6:
    local_a0._0_10_ = *param_5;
    FUN_00403fc0((float10)local_a0._0_10_);
    param_5 = (float10 *)((int)param_5 + 0xc);
    goto LAB_00404789;
  case 0x48:
    bVar5 = pbVar15[1];
    if (bVar5 == 0x68) {
      bVar5 = pbVar15[2];
      local_94 = 5;
      param_4 = pbVar15 + 2;
      local_a0._0_4_ = 4;
    }
    else {
      local_94 = 1;
      local_a0._0_4_ = 4;
    }
    break;
  case 0x4a:
    bVar5 = pbVar15[1];
    local_94 = 3;
    local_a0._0_4_ = 4;
    break;
  case 0x4c:
    bVar5 = pbVar15[1];
    if (bVar5 == 0x6c) {
      bVar5 = pbVar15[2];
      local_94 = 3;
      param_4 = pbVar15 + 2;
      local_a0._0_4_ = 4;
    }
    else {
      local_94 = 2;
      local_a0._0_4_ = 4;
    }
    break;
  case 0x4d:
    strerror(iVar3);
    FUN_00402bb0(extraout_ECX,&local_3c._ptr);
    goto LAB_00404789;
  case 0x4e:
    piVar6 = *(int **)param_5;
    if (local_94 == 5) {
      *(char *)piVar6 = (char)local_1c;
      param_5 = (float10 *)((int)param_5 + 4);
      goto LAB_00404789;
    }
    if (local_94 == 1) {
      *(short *)piVar6 = (short)local_1c;
      goto LAB_004049e2;
    }
    if (local_94 == 2) {
      *piVar6 = local_1c;
      param_5 = (float10 *)((int)param_5 + 4);
      goto LAB_00404789;
    }
    *piVar6 = local_1c;
    if (local_94 == 3) {
      piVar6[1] = local_1c >> 0x1f;
    }
LAB_004049e2:
    param_5 = (float10 *)((int)param_5 + 4);
    goto LAB_00404789;
  case 0x50:
    if ((local_a0._0_4_ == 0) && (local_3c._cnt == uVar7)) {
      local_3c._flag = 8;
      local_3c._cnt = uVar7 | 0x200;
    }
    FUN_00403090(0,*(uint *)param_5,(int *)&local_3c);
    param_5 = (float10 *)((int)param_5 + 4);
    goto LAB_00404789;
  case 0x53:
    if (local_94 - 2U < 2) {
switchD_004047f9_caseD_53:
      _Str = *(wchar_t **)param_5;
      if (_Str == (wchar_t *)0x0) {
        _Str = L"(null)";
      }
      if (local_3c._flag < 0) {
        sVar10 = wcslen(_Str);
      }
      else {
        sVar10 = FUN_00410260((int)_Str,local_3c._flag);
      }
      goto LAB_004049d7;
    }
    FUN_00402bb0((uint)bVar1,&local_3c._ptr);
    param_5 = (float10 *)((int)param_5 + 4);
    goto LAB_00404789;
  case 0x54:
  case 0x5a:
    bVar5 = pbVar15[1];
    local_94 = 0;
    local_a0._0_4_ = 4;
    break;
  case 0x57:
    bVar5 = pbVar15[1];
    local_94 = 2;
    local_a0._0_4_ = 4;
  }
LAB_00404890:
  pbVar15 = param_4;
  if (bVar5 == 0) {
    return local_1c;
  }
  goto LAB_004047e8;
switchD_004047f9_caseD_25:
  if (((local_3c._cnt & 0x4000U) != 0) || (local_1c < local_18)) {
    if ((local_3c._cnt & 0x2000U) == 0) {
      *(undefined1 *)((int)(char **)local_3c._ptr + local_1c) = 0x25;
    }
    else {
      fputc(0x25,(FILE *)local_3c._ptr);
    }
  }
  local_1c = iVar9 + 1;
LAB_00404789:
  uVar13 = (uint)*param_4;
  uVar8 = (uint)(char)*param_4;
  if (uVar8 == 0) {
    return local_1c;
  }
  goto LAB_0040479a;
}

