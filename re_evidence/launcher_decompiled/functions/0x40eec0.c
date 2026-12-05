// rea decompile_all
// name: FUN_0040eec0
// address: 0x40eec0
// body: available
// range: 0x40eec0-0x40ef48 inclusive
// range: 0x40ef60-0x40ef88 inclusive
// range: 0x40ef90-0x40effc inclusive
// range: 0x40f000-0x40f035 inclusive
// range: 0x40f040-0x40f141 inclusive
// range: 0x40f148-0x40f194 inclusive
// range: 0x40f198-0x40f1e7 inclusive
// range: 0x40f1f0-0x40f240 inclusive
// range: 0x40f248-0x40f33e inclusive
// range: 0x40f340-0x40f34c inclusive
// range: 0x40f350-0x40f37a inclusive
// range: 0x40f380-0x40f511 inclusive
// range: 0x40f518-0x40f624 inclusive
// range: 0x40f628-0x40f634 inclusive
// range: 0x40f638-0x40f641 inclusive
// range: 0x40f648-0x40f71e inclusive
// range: 0x40f720-0x40f828 inclusive
// range: 0x40f840-0x40fa69 inclusive
// range: 0x40fa70-0x40fafc inclusive
// non_contiguous: true
// provider: Ghidra 12.2 (ghidra)
// analysis_profile: aeca87655413b72cac9c25d3bdcb7fa0c9a10a560db8df8f95afd8affa2e2776
// limitations: Ghidra Program checkpoint mode is enabled (REA_GHIDRA_CHECKPOINT_DIR). Opening the same target/profile automatically restores saved analysis, names, comments and types; no separate save or restore tool is needed. Restored analysis is retained state, not a fresh discovery.; REA saves initial completed analysis and metadata changes on normal close (close_binary in MCP). A failed save retains the live session for close retry. Cancellation or process failure can lose changes after the last successful save; unfinished initial auto-analysis is not resumable.; The live project is a temporary working copy. Checkpoints persist in REA_GHIDRA_CHECKPOINT_DIR; source executables and caller-selected source projects are not modified.; Default-space addresses use lowercase 0x-prefixed hexadecimal; other address spaces use <percent-encoded-space>:0x<hex>.; Restored owned Program /Users/t/.gemini/antigravity/scratch/kartrider-rs/re_evidence/ghidra_cache/c5e5d4f4f298623950e8ad2f5a31cb0c2a2eae1631f1ed8c47025f53941e4242/program-d8b682ea-d515-4964-b0e2-19e54aee4e2c.gzf (SHA-256 3b70dcbebd0b2eab75b823ec14ed257289c19e5a665f7cab22dc1117af74c8bb); auto-analysis was not rerun.; macOS sessions require a matching executable Ghidra native decompiler; REA checks for it but does not build native components or change Gatekeeper quarantine state.; Known provider defect ghidra-9996 (jump-table-flow-references-omitted): Ghidra 12.2 can omit jump-table flow references and emit incorrect decompiler output for clang -O0 x86-64 switches whose case labels start above zero. Upstream issue https://github.com/NationalSecurityAgency/ghidra/issues/9996 is closed by c93917a622211349998f641de54cfdbe0e0e5bee, milestone 12.2.1, which is not yet released. This limitation is recorded for parsed 12.2 releases whose patch is below 12.2.1, including a zero patch and a suffix, and clears on 12.2.1. REA's verified switch lane compiles with -O2 and does not cover this shape.; Known provider defect ghidra-10154 (jump-table-unrecovered-function-truncated): Ghidra 12.2 leaves an aarch64 switch unrecovered when it is a byte-offset bounded by and-0xff. The function body stops at the indirect branch. Upstream issue https://github.com/NationalSecurityAgency/ghidra/issues/10154 is open and names a Swift -O swift-enum switch; it has no fix commit and no milestone. REA reproduced the unrecovered jump table on the exact 12.2 build with an AArch64 ELF object of that instruction shape. A compare-bounded byte table still recovers. This record stays on every admitted build until a release is known to clear it.; Pseudocode is Ghidra decompiler output, not original source and not text-equivalent to Hopper output.; External functions and functions without an analyzable body return null; other decompiler failures remain explicit.
// pseudocode: provider-specific; not original source


byte * __cdecl FUN_0040eec0(int *param_1,uint *param_2,uint *param_3,int *param_4,uint param_5)

{
  undefined4 *puVar1;
  byte bVar2;
  byte bVar3;
  uint uVar4;
  bool bVar5;
  bool bVar6;
  bool bVar7;
  bool bVar8;
  byte bVar9;
  lconv *plVar10;
  byte *pbVar11;
  undefined4 *puVar12;
  int *piVar13;
  undefined4 *puVar14;
  int iVar15;
  uint uVar16;
  int iVar17;
  byte *pbVar18;
  uint uVar19;
  uint uVar20;
  int iVar21;
  byte *pbVar22;
  byte *pbVar23;
  int iVar24;
  byte *pbVar25;
  uint *local_24;
  uint local_20;
  int local_1c;
  uint *local_18;
  
  plVar10 = localeconv();
  pbVar18 = (byte *)plVar10->decimal_point;
  *param_4 = 0;
  iVar15 = *param_1;
  bVar9 = *(byte *)(iVar15 + 2);
  if (bVar9 == 0x30) {
    pbVar22 = (byte *)(iVar15 + 3);
    do {
      pbVar25 = pbVar22;
      bVar9 = *pbVar25;
      pbVar22 = pbVar25 + 1;
    } while (bVar9 == 0x30);
    local_24 = (uint *)(pbVar25 + (-2 - iVar15));
  }
  else {
    pbVar25 = (byte *)(iVar15 + 2);
    local_24 = (uint *)0x0;
  }
  if ((&DAT_004170c0)[bVar9] == '\0') {
    bVar2 = *pbVar18;
    iVar15 = 0;
    bVar3 = bVar2;
    if (bVar2 == 0) {
      pbVar11 = pbVar25;
    }
    else {
      do {
        if (pbVar25[iVar15] != bVar3) {
          if ((bVar9 & 0xdf) == 0x50) {
            local_20 = 0;
            bVar7 = true;
            pbVar22 = pbVar25;
            goto LAB_0040f075;
          }
          if (local_24 == (uint *)0x0) goto LAB_0040ef36;
          goto LAB_0040fa49;
        }
        iVar15 = iVar15 + 1;
        bVar3 = pbVar18[iVar15];
      } while (bVar3 != 0);
      pbVar11 = pbVar25 + iVar15;
      bVar9 = *pbVar11;
      if ((&DAT_004170c0)[bVar9] != '\0') {
        pbVar22 = pbVar11;
        if (bVar9 != 0x30) {
LAB_0040f1db:
          local_24 = (uint *)0x1;
          pbVar25 = pbVar22;
          goto LAB_0040ef99;
        }
        do {
          bVar9 = pbVar22[1];
          pbVar22 = pbVar22 + 1;
        } while (bVar9 == 0x30);
        if ((&DAT_004170c0)[bVar9] != '\0') goto LAB_0040f1db;
        pbVar25 = pbVar22;
        if (bVar9 == bVar2) {
          if ((bVar2 & 0xdf) != 0x50) {
LAB_0040fa49:
            *param_1 = (int)pbVar25;
            return (byte *)0x0;
          }
          bVar7 = true;
          local_20 = ((int)pbVar11 - (int)pbVar22) * 4;
          local_24 = (uint *)0x1;
          goto LAB_0040f075;
        }
        bVar7 = true;
        local_24 = (uint *)0x1;
        goto LAB_0040efc7;
      }
    }
    if ((bVar9 & 0xdf) != 0x50) {
      if (local_24 != (uint *)0x0) {
        *param_1 = (int)pbVar11;
        return (byte *)0x0;
      }
LAB_0040ef36:
      *param_1 = (int)(pbVar25 + -1);
      return (byte *)local_24;
    }
    local_20 = 0;
    bVar7 = true;
    pbVar22 = pbVar11;
    goto LAB_0040f075;
  }
  local_24 = (uint *)((int)local_24 + 1);
  pbVar11 = (byte *)0x0;
LAB_0040ef99:
  pbVar22 = pbVar25;
  do {
    bVar9 = pbVar22[1];
    pbVar22 = pbVar22 + 1;
  } while ((&DAT_004170c0)[bVar9] != '\0');
  if (bVar9 == *pbVar18) {
    if (pbVar11 == (byte *)0x0) {
      bVar9 = pbVar18[1];
      if (bVar9 == 0) {
        iVar15 = 1;
      }
      else {
        iVar15 = 1;
        do {
          if (pbVar22[iVar15] != bVar9) {
            bVar9 = *pbVar22;
            goto joined_r0x0040f05f;
          }
          iVar15 = iVar15 + 1;
          bVar9 = pbVar18[iVar15];
        } while (bVar9 != 0);
      }
      pbVar11 = pbVar22 + iVar15;
      pbVar22 = pbVar11;
      if ((&DAT_004170c0)[*pbVar11] != '\0') {
        do {
          bVar9 = pbVar22[1];
          pbVar22 = pbVar22 + 1;
        } while ((&DAT_004170c0)[bVar9] != '\0');
        goto LAB_0040efbf;
      }
      if ((*pbVar11 & 0xdf) == 0x50) {
        local_20 = 0;
        bVar7 = false;
        goto LAB_0040f075;
      }
      local_20 = 0;
      *param_1 = (int)pbVar11;
    }
    else {
      local_20 = ((int)pbVar11 - (int)pbVar22) * 4;
      if ((bVar9 & 0xdf) == 0x50) goto LAB_0040f06d;
      *param_1 = (int)pbVar22;
    }
LAB_0040f0d0:
    iVar15 = 0;
    for (pbVar11 = pbVar22 + (-1 - (int)pbVar25); 7 < (int)pbVar11;
        pbVar11 = (byte *)((int)pbVar11 >> 1)) {
      iVar15 = iVar15 + 1;
    }
    puVar12 = (undefined4 *)FUN_0040b7a0(iVar15);
    local_18 = puVar12 + 5;
    if (pbVar18[1] == 0) {
      local_1c = 0;
    }
    else {
      iVar15 = 0;
      do {
        local_1c = iVar15 + 1;
        iVar17 = iVar15 + 2;
        iVar15 = local_1c;
      } while (pbVar18[iVar17] != 0);
    }
    local_24 = local_18;
    if (pbVar25 < pbVar22) {
      uVar20 = 0;
      iVar15 = 0;
      do {
        while( true ) {
          bVar9 = pbVar22[-1];
          pbVar11 = pbVar22 + -1;
          if (bVar9 == pbVar18[local_1c]) break;
          if (iVar15 == 0x20) {
            *local_24 = uVar20;
            local_24 = local_24 + 1;
            bVar9 = pbVar22[-1];
            uVar20 = 0;
            iVar15 = 0;
            iVar17 = 4;
          }
          else {
            iVar17 = iVar15 + 4;
          }
          uVar20 = uVar20 | ((byte)(&DAT_004170c0)[bVar9] & 0xf) << ((byte)iVar15 & 0x1f);
          pbVar22 = pbVar11;
          iVar15 = iVar17;
          if (pbVar11 <= pbVar25) goto LAB_0040f256;
        }
        pbVar22 = pbVar11 + -local_1c;
      } while (pbVar25 < pbVar22);
LAB_0040f256:
      uVar16 = 0x1f;
      if (uVar20 != 0) {
        for (; uVar20 >> uVar16 == 0; uVar16 = uVar16 - 1) {
        }
      }
      uVar16 = uVar16 ^ 0x1f;
    }
    else {
      uVar20 = 0;
      uVar16 = 0x20;
    }
    iVar15 = (int)local_24 + (4 - (int)local_18);
    *local_24 = uVar20;
    iVar17 = iVar15 * 8 - uVar16;
    puVar12[4] = iVar15 >> 2;
    uVar16 = *param_2;
    if ((int)uVar16 < iVar17) {
      uVar19 = iVar17 - uVar16;
      iVar15 = FUN_00410200((int)puVar12,uVar19);
      uVar20 = 0;
      if (iVar15 != 0) {
        uVar4 = uVar19 - 1;
        uVar20 = 1;
        local_24._0_1_ = (byte)uVar4;
        if (((local_18[(int)uVar4 >> 5] & 1 << ((byte)local_24 & 0x1f)) != 0) &&
           (uVar20 = 2, uVar4 != 0)) {
          iVar15 = FUN_00410200((int)puVar12,uVar4);
          uVar20 = 3 - (iVar15 == 0);
        }
      }
      FUN_0040b4c0((int)puVar12,uVar19);
      local_20 = local_20 + uVar19;
      if ((int)param_2[2] < (int)local_20) goto LAB_0040f628;
      uVar19 = param_2[1];
      if ((int)local_20 < (int)uVar19) {
        local_20 = uVar19 - local_20;
        if ((int)uVar16 <= (int)local_20) goto LAB_0040f4a6;
        uVar19 = local_20 - 1;
        if (uVar20 == 0) goto LAB_0040f2bb;
        uVar20 = 1;
LAB_0040f2c5:
        uVar16 = uVar16 - local_20;
        if ((local_18[(int)uVar19 >> 5] & 1 << ((byte)uVar19 & 0x1f)) == 0) {
          FUN_0040b4c0((int)puVar12,local_20);
          pbVar18 = (byte *)0x2;
          local_20 = param_2[1];
          goto LAB_0040f6e5;
        }
        FUN_0040b4c0((int)puVar12,local_20);
        local_20 = param_2[1];
        uVar19 = param_2[3];
        if (uVar19 != 2) {
          if (uVar19 != 3) {
            if (uVar19 != 1) {
              pbVar18 = (byte *)0x12;
              goto LAB_0040f325;
            }
            param_5 = (*local_18 | uVar20) & 1;
          }
          if (param_5 == 0) {
            pbVar18 = (byte *)0x2;
            goto LAB_0040f717;
          }
LAB_0040f987:
          puVar12 = FUN_0040c740(puVar12);
LAB_0040f994:
          pbVar18 = (byte *)0x22;
          if (*param_2 - 1 == uVar16) {
            pbVar18 = (byte *)(((puVar12[((int)uVar16 >> 5) + 5] & 1 << ((byte)uVar16 & 0x1f)) == 0)
                              + 0x21);
          }
          goto LAB_0040f325;
        }
        pbVar18 = (byte *)0x2;
        if (param_5 != 1) goto LAB_0040f987;
      }
      else {
        pbVar18 = (byte *)0x1;
LAB_0040f6e5:
        if (uVar20 == 0) goto LAB_0040f325;
        uVar19 = param_2[3];
        if (uVar19 == 2) {
          uVar4 = 1 - param_5;
        }
        else {
          uVar4 = param_5;
          if (uVar19 != 3) {
            if ((uVar19 != 1) || ((uVar20 & 2) == 0)) goto LAB_0040f717;
            uVar4 = (uVar20 | *local_18) & 1;
          }
        }
        if (uVar4 != 0) {
          iVar15 = puVar12[4];
          puVar12 = FUN_0040c740(puVar12);
          if (pbVar18 == (byte *)0x2) goto LAB_0040f994;
          if (iVar15 < (int)puVar12[4]) {
LAB_0040f926:
            FUN_0040b4c0((int)puVar12,1);
            local_20 = local_20 + 1;
            if ((int)param_2[2] < (int)local_20) goto LAB_0040f628;
          }
          else if ((uVar16 & 0x1f) != 0) {
            uVar20 = 0x1f;
            if (puVar12[iVar15 + 4] != 0) {
              for (; (uint)puVar12[iVar15 + 4] >> uVar20 == 0; uVar20 = uVar20 - 1) {
              }
            }
            if ((int)(uVar20 ^ 0x1f) < (int)(0x20 - (uVar16 & 0x1f))) goto LAB_0040f926;
          }
          pbVar18 = (byte *)0x21;
          goto LAB_0040f325;
        }
      }
LAB_0040f717:
      pbVar18 = (byte *)((uint)pbVar18 | 0x10);
LAB_0040f325:
      *param_4 = (int)puVar12;
      *param_3 = local_20;
      return pbVar18;
    }
    if (iVar17 < (int)uVar16) {
      puVar12 = (undefined4 *)FUN_0040be30(puVar12,uVar16 - iVar17);
      local_20 = local_20 - (uVar16 - iVar17);
      if ((int)local_20 <= (int)param_2[2]) {
        uVar19 = param_2[1];
        if ((int)uVar19 <= (int)local_20) goto LAB_0040f320;
        local_18 = puVar12 + 5;
        local_20 = uVar19 - local_20;
        goto joined_r0x0040f49e;
      }
    }
    else if ((int)local_20 <= (int)param_2[2]) {
      uVar19 = param_2[1];
      if ((int)uVar19 <= (int)local_20) {
LAB_0040f320:
        pbVar18 = (byte *)0x1;
        goto LAB_0040f325;
      }
      local_20 = uVar19 - local_20;
joined_r0x0040f49e:
      if ((int)local_20 < (int)uVar16) {
        uVar19 = local_20 - 1;
LAB_0040f2bb:
        uVar20 = 0;
        if (uVar19 != 0) {
          uVar20 = FUN_00410200((int)puVar12,uVar19);
        }
        goto LAB_0040f2c5;
      }
      uVar20 = 0;
LAB_0040f4a6:
      uVar4 = param_2[3];
      if (uVar4 == 2) {
        if (param_5 == 0) goto LAB_0040f8a5;
      }
      else if (uVar4 == 3) {
        if (param_5 != 0) goto LAB_0040f8a5;
      }
      else if ((uVar4 == 1) && (uVar16 == local_20)) {
        if ((uVar16 != 1) && (uVar20 == 0)) {
          iVar15 = FUN_00410200((int)puVar12,uVar16 - 1);
          if (iVar15 == 0) goto LAB_0040f4f0;
          uVar19 = param_2[1];
        }
LAB_0040f8a5:
        puVar12[4] = 1;
        *local_18 = 1;
LAB_0040f43e:
        *param_4 = (int)puVar12;
        *param_3 = uVar19;
        piVar13 = _errno();
        *piVar13 = 0x22;
        return (byte *)0x62;
      }
LAB_0040f4f0:
      FUN_0040b890(puVar12);
LAB_0040f4f8:
      piVar13 = _errno();
      *piVar13 = 0x22;
      return (byte *)0x50;
    }
LAB_0040f628:
    FUN_0040b890(puVar12);
LAB_0040f52f:
    piVar13 = _errno();
    *piVar13 = 0x22;
    uVar16 = param_2[3];
    if (uVar16 == 2) {
      if (param_5 == 0) {
        return (byte *)0xa3;
      }
    }
    else {
      if (uVar16 != 3) {
LAB_0040f54f:
        param_5 = uVar16;
      }
      if (param_5 != 0) {
        return (byte *)0xa3;
      }
    }
  }
  else {
    if (pbVar11 == (byte *)0x0) {
joined_r0x0040f05f:
      if ((bVar9 & 0xdf) == 0x50) {
        local_20 = 0;
LAB_0040f06d:
        bVar7 = false;
        goto LAB_0040f075;
      }
      local_20 = 0;
      *param_1 = (int)pbVar22;
      goto LAB_0040f0d0;
    }
LAB_0040efbf:
    bVar7 = false;
LAB_0040efc7:
    local_20 = ((int)pbVar11 - (int)pbVar22) * 4;
    if ((bVar9 & 0xdf) != 0x50) {
      *param_1 = (int)pbVar22;
LAB_0040efe5:
      if (bVar7) {
        return (byte *)0x0;
      }
      goto LAB_0040f0d0;
    }
LAB_0040f075:
    bVar9 = pbVar22[1];
    if (bVar9 == 0x2b) {
      bVar6 = false;
LAB_0040f091:
      pbVar11 = pbVar22 + 2;
      uVar16 = (uint)(byte)(&DAT_004170c0)[pbVar22[2]];
      if (uVar16 != 0) goto LAB_0040f20a;
LAB_0040f0a7:
      *param_1 = (int)pbVar22;
      if (local_24 != (uint *)0x0) {
        if (bVar7) {
          return (byte *)0x0;
        }
        goto LAB_0040f0d0;
      }
LAB_0040f225:
      *param_1 = (int)(pbVar25 + -1);
      if (bVar7) {
        return (byte *)0x0;
      }
      goto LAB_0040f0d0;
    }
    if (bVar9 == 0x2d) {
      bVar6 = true;
      goto LAB_0040f091;
    }
    bVar6 = false;
    uVar16 = (uint)(byte)(&DAT_004170c0)[bVar9];
    pbVar11 = pbVar22 + 1;
    if (uVar16 == 0) goto LAB_0040f0a7;
LAB_0040f20a:
    if (0x19 < uVar16) {
      *param_1 = (int)pbVar22;
      if (local_24 != (uint *)0x0) goto LAB_0040efe5;
      goto LAB_0040f225;
    }
    pbVar23 = pbVar11 + 1;
    uVar20 = uVar16 - 0x10;
    uVar19 = (uint)(byte)(&DAT_004170c0)[pbVar11[1]];
    if (uVar19 == 0) {
      if (bVar6) {
        uVar20 = 0x10 - uVar16;
      }
      if (local_24 == (uint *)0x0) {
        *param_1 = (int)(pbVar25 + -1);
        if (bVar7) {
          return (byte *)0x0;
        }
      }
      else {
        *param_1 = (int)pbVar23;
        if (bVar7) {
          return (byte *)0x0;
        }
      }
LAB_0040fa37:
      local_20 = local_20 + uVar20;
      goto LAB_0040f0d0;
    }
    bVar8 = false;
    do {
      if (0x19 < uVar19) break;
      bVar5 = 0x7ffffff < uVar20;
      pbVar23 = pbVar23 + 1;
      uVar20 = (uVar19 - 0x10) + uVar20 * 10;
      bVar8 = (bool)(bVar8 | bVar5);
      uVar19 = (uint)(byte)(&DAT_004170c0)[*pbVar23];
    } while (uVar19 != 0);
    if (bVar6) {
      uVar20 = -uVar20;
    }
    if (local_24 == (uint *)0x0) {
      pbVar23 = pbVar25 + -1;
    }
    *param_1 = (int)pbVar23;
    if (bVar7) {
      return (byte *)0x0;
    }
    if (!bVar8) goto LAB_0040fa37;
    uVar16 = param_2[3];
    if (bVar6) {
      if (uVar16 == 2) {
        if (param_5 != 0) goto LAB_0040f4f8;
      }
      else if ((uVar16 != 3) || (param_5 == 0)) goto LAB_0040f4f8;
      puVar12 = (undefined4 *)FUN_0040b7a0(0);
      puVar12[4] = 1;
      puVar12[5] = 1;
      uVar19 = param_2[1];
      goto LAB_0040f43e;
    }
    if (uVar16 == 2) {
      if (param_5 != 0) goto LAB_0040f570;
      piVar13 = _errno();
      *piVar13 = 0x22;
      uVar16 = param_2[3];
      if (uVar16 == 2) {
        return (byte *)0xa3;
      }
      if (uVar16 == 3) goto LAB_0040f570;
      goto LAB_0040f54f;
    }
    if (uVar16 != 3) {
      if (uVar16 != 1) goto LAB_0040f570;
      goto LAB_0040f52f;
    }
    if (param_5 != 0) {
      piVar13 = _errno();
      *piVar13 = 0x22;
      uVar16 = param_2[3];
      if (uVar16 != 2) {
        if (uVar16 == 3) {
          return (byte *)0xa3;
        }
        goto LAB_0040f54f;
      }
    }
  }
LAB_0040f570:
  uVar16 = *param_2 & 0x1f;
  iVar24 = (int)*param_2 >> 5;
  iVar21 = (iVar24 + 1) - (uint)(uVar16 == 0);
  iVar15 = 0;
  iVar17 = iVar21;
  while (iVar17 = iVar17 >> 1, iVar17 != 0) {
    iVar15 = iVar15 + 1;
  }
  iVar15 = FUN_0040b7a0(iVar15);
  *param_4 = iVar15;
  *(int *)(iVar15 + 0x10) = iVar21;
  if (iVar24 < 1) {
    iVar17 = 0;
    goto LAB_0040f5f6;
  }
  puVar1 = (undefined4 *)(iVar15 + 0x14 + iVar24 * 4);
  puVar12 = (undefined4 *)(iVar15 + 0x14);
  if (((int)puVar1 - (int)puVar12 & 4U) == 0) {
LAB_0040f5e0:
    do {
      *puVar12 = 0xffffffff;
      puVar14 = puVar12 + 2;
      puVar12[1] = 0xffffffff;
      puVar12 = puVar14;
    } while (puVar1 != puVar14);
  }
  else {
    *puVar12 = 0xffffffff;
    if (puVar1 != (undefined4 *)(iVar15 + 0x18)) {
      puVar12 = (undefined4 *)(iVar15 + 0x18);
      goto LAB_0040f5e0;
    }
  }
  iVar17 = iVar24;
LAB_0040f5f6:
  if (iVar24 < iVar21) {
    *(uint *)(iVar15 + 0x14 + iVar17 * 4) = 0xffffffff >> (-(char)uVar16 & 0x1fU);
  }
  *param_3 = param_2[2];
  return (byte *)0x11;
}

