// rea decompile_all
// name: FUN_0040cca0
// address: 0x40cca0
// body: available
// range: 0x40cca0-0x40cd02 inclusive
// range: 0x40cd08-0x40cd57 inclusive
// range: 0x40cd60-0x40cda6 inclusive
// range: 0x40cdb0-0x40cdcb inclusive
// range: 0x40cdd0-0x40cdd7 inclusive
// range: 0x40cde0-0x40cee2 inclusive
// range: 0x40cf00-0x40cf4a inclusive
// range: 0x40cf50-0x40d0e7 inclusive
// range: 0x40d0f0-0x40d1ae inclusive
// range: 0x40d1b0-0x40d28d inclusive
// range: 0x40d290-0x40d35a inclusive
// range: 0x40d360-0x40d37e inclusive
// range: 0x40d380-0x40d41b inclusive
// range: 0x40d420-0x40d84c inclusive
// range: 0x40d860-0x40da0d inclusive
// range: 0x40da10-0x40da62 inclusive
// range: 0x40da68-0x40dafc inclusive
// range: 0x40db00-0x40db24 inclusive
// range: 0x40db28-0x40dc1c inclusive
// range: 0x40dc20-0x40dc63 inclusive
// range: 0x40dc68-0x40dc74 inclusive
// range: 0x40dc78-0x40dd30 inclusive
// range: 0x40dd40-0x40de28 inclusive
// range: 0x40de30-0x40dea4 inclusive
// range: 0x40dea8-0x40df0b inclusive
// range: 0x40df10-0x40df68 inclusive
// range: 0x40df70-0x40df82 inclusive
// range: 0x40df88-0x40dfde inclusive
// range: 0x40dfe0-0x40dff6 inclusive
// range: 0x40e000-0x40e0e8 inclusive
// range: 0x40e0f0-0x40e2b1 inclusive
// range: 0x40e2b8-0x40e2d9 inclusive
// range: 0x40e2e0-0x40e329 inclusive
// range: 0x40e330-0x40e362 inclusive
// range: 0x40e368-0x40e440 inclusive
// range: 0x40e448-0x40e484 inclusive
// range: 0x40e488-0x40e49e inclusive
// range: 0x40e4a0-0x40e4c8 inclusive
// range: 0x40e4d0-0x40e4f6 inclusive
// range: 0x40e500-0x40e5a6 inclusive
// range: 0x40e5b0-0x40e5bc inclusive
// range: 0x40e5c0-0x40ec24 inclusive
// range: 0x40ec28-0x40eceb inclusive
// non_contiguous: true
// provider: Ghidra 12.2 (ghidra)
// analysis_profile: aeca87655413b72cac9c25d3bdcb7fa0c9a10a560db8df8f95afd8affa2e2776
// limitations: Ghidra Program checkpoint mode is enabled (REA_GHIDRA_CHECKPOINT_DIR). Opening the same target/profile automatically restores saved analysis, names, comments and types; no separate save or restore tool is needed. Restored analysis is retained state, not a fresh discovery.; REA saves initial completed analysis and metadata changes on normal close (close_binary in MCP). A failed save retains the live session for close retry. Cancellation or process failure can lose changes after the last successful save; unfinished initial auto-analysis is not resumable.; The live project is a temporary working copy. Checkpoints persist in REA_GHIDRA_CHECKPOINT_DIR; source executables and caller-selected source projects are not modified.; Default-space addresses use lowercase 0x-prefixed hexadecimal; other address spaces use <percent-encoded-space>:0x<hex>.; Restored owned Program /Users/t/.gemini/antigravity/scratch/kartrider-rs/re_evidence/ghidra_cache/c5e5d4f4f298623950e8ad2f5a31cb0c2a2eae1631f1ed8c47025f53941e4242/program-d8b682ea-d515-4964-b0e2-19e54aee4e2c.gzf (SHA-256 3b70dcbebd0b2eab75b823ec14ed257289c19e5a665f7cab22dc1117af74c8bb); auto-analysis was not rerun.; macOS sessions require a matching executable Ghidra native decompiler; REA checks for it but does not build native components or change Gatekeeper quarantine state.; Known provider defect ghidra-9996 (jump-table-flow-references-omitted): Ghidra 12.2 can omit jump-table flow references and emit incorrect decompiler output for clang -O0 x86-64 switches whose case labels start above zero. Upstream issue https://github.com/NationalSecurityAgency/ghidra/issues/9996 is closed by c93917a622211349998f641de54cfdbe0e0e5bee, milestone 12.2.1, which is not yet released. This limitation is recorded for parsed 12.2 releases whose patch is below 12.2.1, including a zero patch and a suffix, and clears on 12.2.1. REA's verified switch lane compiles with -O2 and does not cover this shape.; Known provider defect ghidra-10154 (jump-table-unrecovered-function-truncated): Ghidra 12.2 leaves an aarch64 switch unrecovered when it is a byte-offset bounded by and-0xff. The function body stops at the indirect branch. Upstream issue https://github.com/NationalSecurityAgency/ghidra/issues/10154 is open and names a Swift -O swift-enum switch; it has no fix commit and no milestone. REA reproduced the unrecovered jump table on the exact 12.2 build with an AArch64 ELF object of that instruction shape. A compare-bounded byte table still recovers. This record stays on every admitted build until a release is known to clear it.; Pseudocode is Ghidra decompiler output, not original source and not text-equivalent to Hopper output.; External functions and functions without an analyzable body return null; other decompiler failures remain explicit.
// pseudocode: provider-specific; not original source


byte * __cdecl FUN_0040cca0(byte *param_1,int *param_2,uint *param_3,uint *param_4,uint *param_5)

{
  double dVar1;
  uint uVar2;
  uint uVar3;
  bool bVar4;
  bool bVar5;
  ulonglong uVar6;
  undefined4 *puVar7;
  lconv *plVar8;
  size_t sVar9;
  uint uVar10;
  uint uVar11;
  undefined4 *puVar12;
  undefined4 *puVar13;
  int iVar14;
  uint uVar15;
  int *piVar16;
  byte *pbVar17;
  uint *puVar18;
  uint *puVar19;
  uint *puVar20;
  int *piVar21;
  byte *pbVar22;
  uint uVar23;
  uint uVar24;
  int iVar25;
  byte bVar26;
  int iVar27;
  uint uVar28;
  uint uVar29;
  int iVar30;
  byte *pbVar31;
  byte *pbVar32;
  float10 fVar33;
  uint local_a4;
  uint local_9c;
  uint local_98;
  uint local_88;
  uint local_80;
  uint local_7c;
  int local_74;
  double local_68;
  byte *local_60;
  uint local_5c;
  double local_58;
  undefined8 local_50;
  byte *local_48;
  byte *local_40;
  uint uStack_3c;
  byte *local_38;
  undefined4 *local_34;
  uint local_2c;
  int local_28;
  byte *local_24;
  uint local_20;
  uint local_1c;
  byte *local_18;
  undefined4 *local_14;
  
  plVar8 = localeconv();
  pbVar17 = (byte *)plVar8->decimal_point;
  sVar9 = strlen((char *)pbVar17);
  local_24 = (byte *)0x0;
  local_14 = (undefined4 *)0x0;
  uVar2 = *param_3;
  pbVar31 = param_1;
LAB_0040cce8:
  bVar26 = *pbVar31;
  switch(bVar26) {
  case 0:
switchD_0040ccfc_caseD_0:
    if (param_2 != (int *)0x0) {
      *param_2 = (int)param_1;
    }
    return (byte *)0x6;
  default:
    local_7c = 0;
    local_18 = pbVar31;
    goto LAB_0040cd17;
  case 9:
  case 10:
  case 0xb:
  case 0xc:
  case 0xd:
  case 0x20:
    goto switchD_0040ccfc_caseD_9;
  case 0x2b:
    local_7c = 0;
    break;
  case 0x2d:
    local_7c = 1;
  }
  local_18 = pbVar31 + 1;
  bVar26 = pbVar31[1];
  if (bVar26 != 0) {
LAB_0040cd17:
    if (bVar26 != 0x30) {
      uVar24 = (uint)(char)bVar26;
      uVar10 = 0;
      local_a4 = param_3[4];
      uVar11 = uVar10;
      if ('/' < (char)bVar26) goto LAB_0040cd40;
      if (*pbVar17 != bVar26) goto LAB_0040d2b3;
      goto LAB_0040cfcf;
    }
    if ((local_18[1] & 0xdf) != 0x58) goto LAB_0040cf80;
    local_24 = FUN_0040eec0((int *)&local_18,param_3,param_4,(int *)&local_14,local_7c);
    if (local_24 != (byte *)0x6) goto LAB_0040d08c;
    local_18 = param_1;
    if (param_2 != (int *)0x0) {
      *param_2 = (int)param_1;
    }
    goto LAB_0040d0af;
  }
  goto switchD_0040ccfc_caseD_0;
switchD_0040ccfc_caseD_9:
  pbVar31 = pbVar31 + 1;
  goto LAB_0040cce8;
LAB_0040cf80:
  do {
    local_18 = local_18 + 1;
    bVar26 = *local_18;
  } while (bVar26 == 0x30);
  if (bVar26 == 0) goto LAB_0040d08c;
  uVar24 = (uint)(char)bVar26;
  uVar10 = 1;
  local_a4 = param_3[4];
  uVar11 = uVar10;
  if ((char)bVar26 < '0') {
    if (bVar26 != *pbVar17) goto LAB_0040d08c;
LAB_0040cfcf:
    uVar29 = 0;
    local_34 = (undefined4 *)0x0;
    bVar26 = pbVar17[1];
    pbVar31 = (byte *)0x0;
    local_38 = local_18;
    uVar11 = uVar10;
    if (bVar26 != 0) goto LAB_0040d36c;
    local_5c = (uint)(char)local_18[1];
    local_18 = local_18 + 1;
LAB_0040d00a:
    if (local_5c == 0x30) {
      pbVar17 = local_18;
      do {
        local_40 = pbVar17;
        pbVar17 = local_40 + 1;
        local_5c = (uint)(char)*pbVar17;
      } while (local_5c == 0x30);
      local_40 = local_40 + (1 - (int)local_18);
      local_18 = pbVar17;
    }
    else {
      local_40 = (byte *)0x0;
    }
    if (local_5c - 0x31 < 9) {
      local_5c = local_5c - 0x30;
      pbVar22 = (byte *)0x1;
      pbVar17 = (byte *)0x0;
      local_38 = local_18;
      local_60 = local_40 + 1;
      goto LAB_0040e7c0;
    }
    if ((local_5c & 0xffffffdf) == 0x45) {
      pbVar17 = (byte *)0x0;
      pbVar31 = (byte *)0x0;
      local_60 = (byte *)0x0;
      bVar5 = true;
      uVar11 = uVar10;
LAB_0040ce1c:
      if (uVar10 != 0 || local_40 != (byte *)0x0) {
LAB_0040ce26:
        pbVar22 = local_18;
        param_1 = local_18;
        bVar26 = local_18[1];
        if (bVar26 == 0x2b) {
          bVar4 = false;
LAB_0040ce5b:
          bVar26 = local_18[2];
          local_18 = local_18 + 2;
        }
        else {
          if (bVar26 == 0x2d) {
            bVar4 = true;
            goto LAB_0040ce5b;
          }
          bVar4 = false;
          local_18 = local_18 + 1;
        }
        uVar24 = (uint)(char)bVar26;
        uVar10 = uVar24 - 0x30;
        if (uVar10 < 10) {
          pbVar22 = local_18;
          if (uVar24 == 0x30) {
            do {
              pbVar22 = local_18 + 1;
              uVar24 = (uint)(char)*pbVar22;
              local_18 = pbVar22;
            } while (uVar24 == 0x30);
            local_5c = 0;
            if (8 < uVar24 - 0x31) goto LAB_0040d0f8;
            uVar10 = uVar24 - 0x30;
          }
          local_18 = pbVar22 + 1;
          uVar24 = (uint)(char)pbVar22[1];
          if ((int)uVar24 < 0x30) {
LAB_0040e85a:
            local_5c = 19999;
            if ((int)uVar10 < 20000) {
              local_5c = uVar10;
            }
          }
          else {
            do {
              if (0x39 < (int)uVar24) break;
              local_18 = local_18 + 1;
              uVar10 = (uVar24 - 0x30) + uVar10 * 10;
              uVar24 = (uint)(char)*local_18;
            } while (0x2f < (int)uVar24);
            local_5c = 19999;
            if ((int)local_18 - (int)pbVar22 < 9) goto LAB_0040e85a;
          }
          uVar10 = -local_5c;
          if (!bVar4) {
            uVar10 = local_5c;
          }
          local_5c = uVar10;
        }
        else {
          local_5c = 0;
          local_18 = pbVar22;
        }
LAB_0040d0f8:
        if (pbVar31 != (byte *)0x0) {
          local_80 = local_5c - (int)local_60;
          uVar11 = param_3[3] & 3;
          local_88 = uVar11 - local_7c;
          if (uVar11 != 2) goto LAB_0040d133;
LAB_0040d14f:
          if (pbVar17 == (byte *)0x0) {
            pbVar17 = pbVar31;
          }
          goto LAB_0040d15c;
        }
        if (local_40 != (byte *)0x0 || uVar11 != 0) goto LAB_0040d08c;
        if (bVar5) goto LAB_0040d070;
        if (uVar24 == 0x69) {
LAB_0040e6de:
          iVar25 = FUN_004100f0(&local_18,"nf");
          if (iVar25 != 0) {
            local_18 = local_18 + -1;
            iVar25 = FUN_004100f0(&local_18,"inity");
            if (iVar25 == 0) {
              local_18 = local_18 + 1;
            }
            local_24 = (byte *)0x3;
LAB_0040d341:
            *param_4 = param_3[2] + 1;
            goto LAB_0040d08c;
          }
        }
        else {
LAB_0040d2b3:
          if ((int)uVar24 < 0x6a) {
            if (uVar24 == 0x49) goto LAB_0040e6de;
            if (uVar24 == 0x4e) goto LAB_0040d2ce;
          }
          else if (uVar24 == 0x6e) {
LAB_0040d2ce:
            iVar25 = FUN_004100f0(&local_18,"an");
            if (iVar25 != 0) {
              local_24 = (byte *)0x4;
              *param_4 = param_3[2] + 1;
              if (*local_18 != 0x28) goto LAB_0040d08c;
              local_24 = (byte *)FUN_0040fb00(&local_18,param_3,param_5);
              goto LAB_0040d341;
            }
          }
        }
      }
    }
    else if (local_40 != (byte *)0x0 || uVar10 != 0) goto LAB_0040d08c;
LAB_0040d070:
    local_24 = (byte *)0x6;
    local_18 = param_1;
    goto LAB_0040d08c;
  }
LAB_0040cd40:
  local_38 = local_18;
  local_34 = (undefined4 *)0x0;
  uVar29 = 0;
  pbVar31 = (byte *)0x0;
  uVar10 = (uint)bVar26;
  do {
    bVar26 = (byte)uVar10;
    if (0x39 < (int)uVar24) break;
    if ((int)pbVar31 < 9) {
      local_34 = (undefined4 *)((uVar24 - 0x30) + (int)local_34 * 10);
    }
    else if ((int)pbVar31 < 0x10) {
      uVar29 = (uVar24 - 0x30) + uVar29 * 10;
    }
    local_18 = local_18 + 1;
    pbVar31 = pbVar31 + 1;
    bVar26 = *local_18;
    uVar24 = (uint)(char)bVar26;
    uVar10 = uVar24;
  } while (0x2f < (int)uVar24);
  if (*pbVar17 != bVar26) {
    local_40 = (byte *)0x0;
    local_60 = (byte *)0x0;
    bVar5 = false;
    pbVar17 = pbVar31;
LAB_0040ce08:
    if ((uVar24 & 0xffffffdf) == 0x45) {
      uVar10 = uVar11 | (uint)pbVar31;
      goto LAB_0040ce1c;
    }
    local_5c = 0;
    goto LAB_0040d0f8;
  }
  bVar26 = pbVar17[1];
  if (bVar26 == 0) {
    iVar25 = 1;
  }
  else {
LAB_0040d36c:
    iVar25 = 1;
    do {
      if (local_18[iVar25] != bVar26) {
        local_40 = (byte *)0x0;
        local_60 = (byte *)0x0;
        bVar5 = false;
        pbVar17 = pbVar31;
        goto LAB_0040ce08;
      }
      iVar25 = iVar25 + 1;
      bVar26 = pbVar17[iVar25];
    } while (bVar26 != 0);
  }
  local_18 = local_18 + iVar25;
  local_5c = (uint)(char)*local_18;
  uVar10 = uVar11;
  if (pbVar31 == (byte *)0x0) goto LAB_0040d00a;
  local_5c = local_5c - 0x30;
  pbVar17 = pbVar31;
  if (local_5c < 10) {
    if (local_5c == 0) {
      local_40 = (byte *)0x1;
      local_60 = (byte *)0x0;
      goto LAB_0040daae;
    }
    local_60 = (byte *)0x1;
    do {
      pbVar22 = pbVar31 + 1;
      uVar10 = uVar11;
      if ((int)pbVar31 < 9) {
LAB_0040e7c0:
        local_40 = (byte *)0x0;
        local_34 = (undefined4 *)(local_5c + (int)local_34 * 10);
        pbVar31 = pbVar22;
        uVar11 = uVar10;
      }
      else {
        local_40 = (byte *)0x0;
        pbVar31 = pbVar22;
        if ((int)pbVar22 < 0x11) {
          uVar29 = local_5c + uVar29 * 10;
        }
      }
LAB_0040daae:
      while( true ) {
        pbVar22 = local_18 + 1;
        uVar24 = (uint)(char)local_18[1];
        local_5c = uVar24 - 0x30;
        local_18 = pbVar22;
        if (9 < local_5c) {
          bVar5 = true;
          goto LAB_0040ce08;
        }
        pbVar22 = local_40 + 1;
        if (local_5c != 0) break;
        local_40 = pbVar22;
      }
      local_60 = local_60 + (int)pbVar22;
      if (pbVar22 == (byte *)0x1) {
      }
      else {
        pbVar22 = pbVar31;
        do {
          pbVar32 = pbVar22 + 1;
          if ((int)pbVar22 < 9) {
            local_34 = (undefined4 *)((int)local_34 * 10);
          }
          else if ((int)pbVar32 < 0x11) {
            uVar29 = uVar29 * 10;
          }
          pbVar22 = pbVar32;
        } while (pbVar32 != local_40 + (int)pbVar31);
        pbVar31 = local_40 + (int)pbVar31;
      }
    } while( true );
  }
  if ((*local_18 & 0xdf) == 0x45) {
    local_40 = (byte *)0x0;
    local_60 = (byte *)0x0;
    bVar5 = true;
    goto LAB_0040ce26;
  }
  uVar11 = param_3[3] & 3;
  if (uVar11 != 2) {
    local_80 = 0;
    local_60 = (byte *)0x0;
    local_5c = 0;
LAB_0040d133:
    local_88 = local_7c + 1;
    if (uVar11 != 3) {
      local_88 = (uint)(uVar11 == 0);
    }
    goto LAB_0040d14f;
  }
  local_88 = 2 - local_7c;
  local_80 = 0;
  local_60 = (byte *)0x0;
  local_5c = 0;
LAB_0040d15c:
  local_24 = (byte *)0x1;
  pbVar22 = (byte *)0x11;
  if ((int)pbVar31 < 0x12) {
    pbVar22 = pbVar31;
  }
  local_50 = (double)local_34;
  if (9 < (int)pbVar31) {
    local_50 = (double)uVar29 + *(double *)(&DAT_0041a098 + (int)pbVar22 * 8) * local_50;
  }
  local_40 = (byte *)local_50;
  uStack_3c = local_50._4_4_;
  if ((0x35 < (int)uVar2) || (0xf < (int)pbVar31)) goto LAB_0040d420;
  if (local_80 == 0) {
    iVar25 = 1;
LAB_0040de0e:
    iVar25 = FUN_0040c7f0(param_5,param_4,(ulonglong)local_50,iVar25,local_88,(uint *)&local_24);
    uVar11 = 0;
    local_50 = (double)CONCAT44(uStack_3c,local_40);
    if (iVar25 != 0) goto LAB_0040d08c;
  }
  else {
    if ((int)local_80 < 1) {
      if (-0x17 < (int)local_80) {
        local_50 = local_50 / *(double *)(&DAT_0041a0e0 + ((int)local_60 - local_5c) * 8);
LAB_0040dde1:
        local_40 = SUB84(local_50,0);
        uStack_3c = (uint)((ulonglong)local_50 >> 0x20);
        iVar25 = 0;
        goto LAB_0040de0e;
      }
    }
    else {
      if ((int)local_80 < 0x17) {
        if ((byte *)local_50 == (byte *)0x0) {
          iVar25 = 0;
          for (uVar11 = local_50._4_4_ | 0x100000; (uVar11 & 1) == 0;
              uVar11 = uVar11 >> 1 | 0x80000000) {
            iVar25 = iVar25 + 1;
          }
          iVar25 = 0x15 - iVar25;
        }
        else {
          iVar25 = 0;
          for (uVar11 = (uint)(byte *)local_50; (uVar11 & 1) == 0; uVar11 = uVar11 >> 1 | 0x80000000
              ) {
            iVar25 = iVar25 + 1;
          }
          iVar25 = 0x35 - iVar25;
        }
        dVar1 = *(double *)(&DAT_0041a0e0 + local_80 * 8);
        iVar25 = FUN_0040c7f0(param_5,param_4,(ulonglong)(local_50 * dVar1),
                              (uint)(*(int *)(&DAT_0041a380 + local_80 * 4) + iVar25 < 0x36),
                              local_88,(uint *)&local_24);
        if (iVar25 != 0) goto LAB_0040d08c;
        uVar11 = 0;
        local_50 = local_50 * dVar1;
        goto LAB_0040d424;
      }
      if ((int)local_80 <= 0x25 - (int)pbVar31) {
        local_50 = local_50 * *(double *)(&DAT_0041a0e0 + (0xf - (int)pbVar31) * 8) *
                   *(double *)(&DAT_0041a0e0 + (local_80 - (0xf - (int)pbVar31)) * 8);
        goto LAB_0040dde1;
      }
    }
LAB_0040d420:
    uVar11 = local_80;
  }
LAB_0040d424:
  pbVar22 = pbVar31 + (uVar11 - (int)pbVar22);
  if ((int)pbVar22 < 1) {
    if (pbVar22 == (byte *)0x0) {
      iVar25 = 0;
    }
    else {
      uVar11 = -(int)pbVar22;
      if ((uVar11 & 0xf) != 0) {
        local_50 = local_50 / *(double *)(&DAT_0041a0e0 + (uVar11 & 0xf) * 8);
        iVar25 = 0;
        if ((uVar11 & 0xfffffff0) == 0) goto LAB_0040d46b;
      }
      uVar10 = (int)uVar11 >> 4;
      if ((int)(uVar11 & 0xfffffff0) < 0x100) {
        uVar6 = (ulonglong)local_50 >> 0x34;
        local_50 = (double)((ulonglong)local_50 & 0x800fffffffffffff | 0x3ff0000000000000);
        iVar25 = ((uint)uVar6 & 0x7ff) - 0x3ff;
LAB_0040dc19:
        iVar14 = 0;
        do {
          if ((uVar10 & 1) != 0) goto LAB_0040dc48;
          uVar10 = (int)uVar10 >> 1;
          iVar27 = iVar14;
          while (iVar14 = iVar27 + 1, (uVar10 & 1) != 0) {
LAB_0040dc48:
            local_50 = local_50 * *(double *)(&UNK_0041a1a0 + iVar14 * 8);
            uVar10 = (int)uVar10 >> 1;
            iVar27 = iVar14;
            if (uVar10 == 0) goto LAB_0040d46b;
          }
          iVar14 = iVar27 + 2;
          uVar10 = (int)uVar10 >> 1;
        } while( true );
      }
      iVar25 = 0;
      uVar11 = uVar10;
      do {
        uVar11 = uVar11 - 0x10;
        iVar25 = iVar25 + -0x3ff + ((uint)((ulonglong)local_50 >> 0x34) & 0x7ff);
        local_50 = (double)((ulonglong)local_50 & 0x800fffffffffffff | 0x3ff0000000000000) * 1e-256;
      } while (0xf < (int)uVar11);
      uVar6 = (ulonglong)local_50 >> 0x34;
      local_50 = (double)((ulonglong)local_50 & 0x800fffffffffffff | 0x3ff0000000000000);
      iVar25 = iVar25 + -0x3ff + ((uint)uVar6 & 0x7ff);
      uVar10 = uVar10 & 0xf;
      if (uVar10 != 0) goto LAB_0040dc19;
    }
  }
  else {
    if (((uint)pbVar22 & 0xf) != 0) {
      local_50 = local_50 * *(double *)(&DAT_0041a0e0 + ((uint)pbVar22 & 0xf) * 8);
      iVar25 = 0;
      if (((uint)pbVar22 & 0xfffffff0) == 0) goto LAB_0040d46b;
    }
    uVar11 = (int)pbVar22 >> 4;
    if ((int)((uint)pbVar22 & 0xfffffff0) < 0x100) {
      uVar6 = (ulonglong)local_50 >> 0x34;
      local_50 = (double)((ulonglong)local_50 & 0x800fffffffffffff | 0x3ff0000000000000);
      iVar25 = ((uint)uVar6 & 0x7ff) - 0x3ff;
LAB_0040dd2d:
      iVar14 = 0;
      do {
        if ((uVar11 & 1) != 0) goto LAB_0040dd55;
        uVar11 = (int)uVar11 >> 1;
        iVar27 = iVar14;
        while (iVar14 = iVar27 + 1, (uVar11 & 1) != 0) {
LAB_0040dd55:
          local_50 = local_50 * *(double *)(&UNK_0041a1e0 + iVar14 * 8);
          uVar11 = (int)uVar11 >> 1;
          iVar27 = iVar14;
          if (uVar11 == 0) goto LAB_0040d46b;
        }
        iVar14 = iVar27 + 2;
        uVar11 = (int)uVar11 >> 1;
      } while( true );
    }
    iVar25 = 0;
    uVar10 = uVar11;
    do {
      uVar10 = uVar10 - 0x10;
      iVar25 = iVar25 + -0x3ff + ((uint)((ulonglong)local_50 >> 0x34) & 0x7ff);
      local_50 = (double)((ulonglong)local_50 & 0x800fffffffffffff | 0x3ff0000000000000) * 1e+256;
    } while (0xf < (int)uVar10);
    uVar6 = (ulonglong)local_50 >> 0x34;
    local_50 = (double)((ulonglong)local_50 & 0x800fffffffffffff | 0x3ff0000000000000);
    iVar25 = iVar25 + -0x3ff + ((uint)uVar6 & 0x7ff);
    uVar11 = uVar11 & 0xf;
    if (uVar11 != 0) goto LAB_0040dd2d;
  }
LAB_0040d46b:
  local_14 = (undefined4 *)FUN_0040c3e0((ulonglong)local_50,(int *)&local_1c,(int *)&local_20);
  local_1c = iVar25 + local_1c;
  uVar11 = local_20 - uVar2;
  if (0 < (int)uVar11) {
    FUN_0040b4c0((int)local_14,uVar11);
    local_1c = uVar11 + local_1c;
    local_20 = uVar2;
  }
  local_9c = (local_1c + local_20) - uVar2;
  if ((int)(param_3[2] + 1) < (int)local_9c) {
    local_50._0_4_ = (byte *)0x0;
    goto LAB_0040e1cf;
  }
  uVar11 = param_3[1];
  if ((int)uVar11 <= (int)local_9c) {
    local_50._0_4_ = (byte *)0x0;
    goto LAB_0040d592;
  }
  uVar10 = local_1c - uVar11;
  if (0 < (int)uVar10) {
    local_14 = (undefined4 *)FUN_0040be30(local_14,uVar10);
    local_20 = local_20 + uVar10;
LAB_0040d560:
    if ((local_a4 == 0) || ((int)uVar11 <= (int)(local_9c + 1))) {
      local_50._0_4_ = (byte *)0x1;
      local_9c = uVar11;
      local_1c = uVar11;
LAB_0040d592:
      puVar12 = (undefined4 *)FUN_0040ff40((int)local_38,(int)pbVar17,(int)pbVar31,local_34,sVar9);
      uVar10 = 0;
      if ((int)local_80 < 0) {
        uVar10 = (int)local_60 - local_5c;
      }
      uVar24 = 0;
      if ((int)local_80 >= 0) {
        uVar24 = local_80;
      }
      iVar25 = 0;
      do {
        local_38 = (byte *)FUN_0040b7a0(puVar12[1]);
        memcpy((undefined4 *)((int)local_38 + 0xc),puVar12 + 3,puVar12[4] * 4 + 8);
        puVar13 = (undefined4 *)FUN_0040b7a0(local_14[1]);
        memcpy(puVar13 + 3,local_14 + 3,local_14[4] * 4 + 8);
        uVar15 = local_1c;
        uVar29 = local_20;
        iVar14 = local_20 - iVar25;
        local_40 = (byte *)FUN_0040b9f0(1);
        iVar27 = uVar15 + iVar25;
        if (iVar27 < 0) {
          uVar23 = uVar24 - iVar27;
          uVar28 = uVar10;
        }
        else {
          uVar28 = iVar27 + uVar10;
          uVar23 = uVar24;
        }
        iVar30 = (uVar29 + uVar15) - uVar2;
        iVar27 = (uVar2 + 1) - iVar14;
        if (iVar30 < (int)uVar11) {
          iVar27 = (iVar30 - uVar11) + iVar27;
        }
        uVar29 = uVar28 + iVar27;
        uVar23 = iVar27 + uVar23;
        uVar15 = uVar23;
        if ((int)uVar29 <= (int)uVar23) {
          uVar15 = uVar29;
        }
        if ((int)uVar28 < (int)uVar15) {
          uVar15 = uVar28;
        }
        if (0 < (int)uVar15) {
          uVar29 = uVar29 - uVar15;
          uVar23 = uVar23 - uVar15;
          uVar28 = uVar28 - uVar15;
        }
        local_34 = puVar13;
        if (0 < (int)uVar10) {
          local_40 = (byte *)FUN_0040bc80((undefined4 *)local_40,uVar10);
          local_34 = (undefined4 *)FUN_0040baa0((int)local_40,(int)puVar13);
          FUN_0040b890(puVar13);
        }
        uVar15 = uVar29 - iVar25;
        if ((int)uVar15 < 1) {
          if (uVar15 != 0) {
            FUN_0040b4c0((int)local_34,iVar25 - uVar29);
          }
        }
        else {
          local_34 = (undefined4 *)FUN_0040be30(local_34,uVar15);
        }
        if (0 < (int)local_80) {
          local_38 = (byte *)FUN_0040bc80((undefined4 *)local_38,uVar24);
        }
        if (0 < (int)uVar23) {
          local_38 = (byte *)FUN_0040be30((undefined4 *)local_38,uVar23);
        }
        if (0 < (int)uVar28) {
          local_40 = (byte *)FUN_0040be30((undefined4 *)local_40,uVar28);
        }
        puVar13 = (undefined4 *)FUN_0040c040((int)local_34,(int)local_38);
        if (((int)puVar13[4] < 2) && (puVar13[5] == 0)) goto LAB_0040e120;
        uVar29 = puVar13[3];
        puVar13[3] = 0;
        uVar15 = FUN_0040bfc0((int)puVar13,(int)local_40);
        if (((int)uVar15 < 1) && (local_88 != 0)) {
          uVar15 = local_88 & 1;
          if (uVar15 == uVar29) {
            local_24 = (byte *)((-(uint)(uVar15 == 0) & 0x10) + 0x11);
            goto LAB_0040e120;
          }
          if (uVar29 != 0) {
            local_24 = (byte *)0x21;
            uVar29 = uVar29 ^ uVar15;
            local_58 = 1.0;
            local_74 = 0;
            local_68 = 1.0;
            local_98 = 0x20;
            local_60 = (byte *)0x0;
            goto LAB_0040d8c6;
          }
          local_24 = (byte *)0x11;
          if (local_9c != uVar11) {
            iVar25 = 0;
            uVar29 = uVar2;
            if ((int)uVar2 < 0x20) {
              iVar25 = 0;
            }
            else {
              do {
                if (local_14[iVar25 + 5] != 0) goto LAB_0040d877;
                uVar29 = uVar29 - 0x20;
                iVar25 = iVar25 + 1;
              } while (0x1f < (int)uVar29);
            }
            if (1 < (int)uVar29) {
              iVar27 = 0;
              for (uVar15 = local_14[iVar25 + 5]; (uVar15 & 1) == 0;
                  uVar15 = uVar15 >> 1 | 0x80000000) {
                iVar27 = iVar27 + 1;
              }
              local_14[iVar25 + 5] = (uint)local_14[iVar25 + 5] >> ((byte)iVar27 & 0x1f);
              if (iVar27 < (int)(uVar29 - 1)) goto LAB_0040d877;
            }
            local_1c = local_9c - 1;
            local_20 = uVar2;
            local_14 = FUN_0040cbb0(local_14,uVar2);
            goto LAB_0040e120;
          }
LAB_0040d877:
          uVar29 = 1;
LAB_0040d87c:
          if ((iVar14 < 2) && ((byte *)local_50 != (byte *)0x0)) {
            local_50._0_4_ = (byte *)0x1;
LAB_0040ea86:
            local_14[4] = 0;
            local_24 = (byte *)0x50;
            local_1c = uVar11;
            goto LAB_0040e120;
          }
          local_58 = 1.0;
          local_74 = 0;
          local_68 = 1.0;
          local_98 = 0x10;
          local_60 = (byte *)0x1;
        }
        else {
          if ((int)uVar15 < 0) {
            if (uVar29 != 0) goto LAB_0040eb0f;
            local_24 = (byte *)0x21;
            if (((1 < iVar14) || (local_9c == uVar11)) || ((byte *)local_50 != (byte *)0x0))
            goto LAB_0040e120;
            puVar13 = (undefined4 *)FUN_0040be30(puVar13,1);
            uVar11 = FUN_0040bfc0((int)puVar13,(int)local_40);
            if ((int)uVar11 < 1) goto LAB_0040e12c;
            local_48 = (byte *)0x11;
            local_50._0_4_ = (byte *)0x0;
LAB_0040e8f3:
            local_24 = local_48;
            local_1c = local_1c - uVar2;
            local_20 = uVar2;
            local_14 = FUN_0040cbb0(local_14,uVar2);
            goto LAB_0040e120;
          }
          if (uVar15 == 0) {
            if (uVar29 == 0) {
              local_24 = (byte *)0x21;
              if (iVar14 == 1) {
                local_48 = (byte *)0x1;
                if (local_9c != uVar11) goto LAB_0040e8f3;
                local_24 = (byte *)0x21;
                if ((local_14[4] == 1) && (local_14[5] == 1)) {
                  local_a4 = 1;
                }
                goto LAB_0040e120;
              }
            }
            else {
              if ((byte *)local_50 != (byte *)0x0) {
                puVar20 = local_14 + 5;
                goto LAB_0040e96b;
              }
              local_24 = (byte *)0x11;
            }
            if ((iVar14 < (int)uVar2) && ((byte *)local_50 == (byte *)0x0)) {
              uVar11 = local_20;
              goto LAB_0040e13b;
            }
            if ((*(byte *)(local_14 + 5) & 1) == 0) goto LAB_0040e120;
            if (uVar29 != 0) goto LAB_0040ec85;
            if (iVar14 == 1) goto LAB_0040ea86;
            iVar25 = local_14[4];
            piVar16 = local_14 + 5;
            goto LAB_0040eb04;
          }
          fVar33 = FUN_00410040((int)puVar13,(int)local_40);
          if ((float10)2.0 < fVar33) {
            fVar33 = fVar33 * (float10)0.5;
            local_68 = (double)fVar33;
            local_58 = local_68;
            if (uVar29 == 0) {
              if (2147483647.0 <= local_68) {
                local_74 = 0;
                local_98 = 0x20;
                local_60 = (byte *)0x1;
              }
              else {
                local_74 = (int)ROUND(local_68);
                local_58 = (double)local_74;
                local_68 = local_68 - local_58;
                if (local_88 == 1) {
                  local_60 = (byte *)0x1;
                  local_98 = 0x20;
                  if (0.0 < local_68) {
LAB_0040e0af:
                    local_74 = local_74 + 1;
                    local_58 = (double)local_74;
                    uVar29 = 0;
                    local_98 = 0x30 - local_98;
                  }
                }
                else {
                  if (local_88 != 2) {
                    local_60 = (byte *)0x1;
                    local_98 = 0x20;
                    goto LAB_0040e07c;
                  }
                  local_98 = 0x20;
                  local_60 = (byte *)0x1;
                }
              }
            }
            else if ((float10)2147483647.0 <= fVar33) {
              local_74 = 0;
              uVar29 = 0;
              local_98 = 0x10;
              local_60 = (byte *)0x0;
            }
            else {
              local_74 = (int)ROUND(fVar33);
              local_58 = (double)local_74;
              local_68 = (double)(fVar33 - (float10)local_74);
              if (local_88 == 1) {
                local_98 = 0x10;
                uVar29 = 0;
                local_60 = (byte *)0x0;
              }
              else {
                if (local_88 == 2) {
                  local_98 = 0x10;
                  local_60 = (byte *)0x0;
                  if (0.0 < local_68) goto LAB_0040e0af;
                }
                else {
                  local_60 = (byte *)0x0;
                  local_98 = 0x10;
LAB_0040e07c:
                  if (0.5 <= (float)local_68) goto LAB_0040e0af;
                }
                uVar29 = 0;
              }
            }
          }
          else {
            if (uVar29 == 0) goto LAB_0040d87c;
            uVar29 = 0;
            local_58 = 1.0;
            local_74 = 0;
            local_68 = 1.0;
            local_98 = 0x20;
            local_60 = (byte *)0x0;
          }
        }
LAB_0040d8c6:
        uVar23 = local_1c;
        uVar15 = local_20;
        if (((byte *)local_50 == (byte *)0x0) && ((int)local_20 < (int)uVar2)) {
          uVar28 = uVar2 - local_20;
          local_14 = (undefined4 *)FUN_0040be30(local_14,uVar28);
          local_1c = local_1c - uVar28;
          local_20 = uVar2;
        }
        local_48 = (byte *)FUN_0040c3e0((ulonglong)local_58,(int *)&local_2c,&local_28);
        if ((int)local_2c < 0) {
          FUN_0040b4c0((int)local_48,-local_2c);
        }
        else if (local_2c != 0) {
          local_48 = (byte *)FUN_0040be30((undefined4 *)local_48,local_2c);
        }
        puVar7 = local_14;
        if (local_60 == (byte *)0x0) {
          local_14 = FUN_0040ed00((int)local_14,(int)local_48);
          iVar25 = local_14[4];
          if (iVar25 + -1 < (int)puVar7[4]) {
            uVar28 = 0x1f;
            if (local_14[iVar25 + 4] != 0) {
              for (; (uint)local_14[iVar25 + 4] >> uVar28 == 0; uVar28 = uVar28 - 1) {
              }
            }
            uVar3 = 0x1f;
            if (puVar7[iVar25 + 4] != 0) {
              for (; (uint)puVar7[iVar25 + 4] >> uVar3 == 0; uVar3 = uVar3 - 1) {
              }
            }
            if ((int)(uVar3 ^ 0x1f) <= (int)(uVar28 ^ 0x1f)) goto LAB_0040d9a0;
          }
          if ((byte *)local_50 != (byte *)0x0) {
            local_20 = local_20 + 1;
            local_50._0_4_ = (byte *)(uint)(local_20 != uVar2);
            goto LAB_0040d9a0;
          }
          FUN_0040b4c0((int)local_14,1);
          local_1c = local_1c + 1;
          FUN_0040b890((undefined4 *)local_48);
          FUN_0040b890(puVar7);
          if (uVar29 != 0) goto LAB_0040e12c;
          local_9c = local_9c + 1;
LAB_0040dfc1:
          iVar25 = FUN_0040b630((int)local_14);
          local_50._0_4_ = (byte *)0x0;
        }
        else {
          local_14 = (undefined4 *)FUN_0040c040((int)local_14,(int)local_48);
          if ((byte *)local_50 == (byte *)0x0) {
            iVar25 = puVar7[4];
            if (iVar25 + -1 < (int)local_14[4]) {
              uVar28 = 0x1f;
              if (local_14[iVar25 + 4] != 0) {
                for (; (uint)local_14[iVar25 + 4] >> uVar28 == 0; uVar28 = uVar28 - 1) {
                }
              }
              uVar3 = 0x1f;
              if (puVar7[iVar25 + 4] != 0) {
                for (; (uint)puVar7[iVar25 + 4] >> uVar3 == 0; uVar3 = uVar3 - 1) {
                }
              }
              if ((int)(uVar28 ^ 0x1f) <= (int)(uVar3 ^ 0x1f)) goto LAB_0040d9a0;
            }
            if (local_9c != uVar11) {
              local_14 = (undefined4 *)FUN_0040be30(local_14,1);
              local_1c = local_1c - 1;
              local_9c = local_9c - 1;
              FUN_0040b890((undefined4 *)local_48);
              FUN_0040b890(puVar7);
              goto LAB_0040dfc1;
            }
            local_20 = local_20 - 1;
            local_50._0_4_ = local_60;
          }
LAB_0040d9a0:
          FUN_0040b890((undefined4 *)local_48);
          FUN_0040b890(puVar7);
          if (uVar29 != 0) goto LAB_0040e120;
          if ((local_20 + local_1c == uVar23 + uVar15) && (local_74 != 0)) {
            local_58 = local_58 * 5e-16;
            if (-local_58 <= local_68 - 0.5) {
              if ((local_58 < local_68 - 0.5) && (local_68 < 1.0 - local_58)) goto LAB_0040e110;
            }
            else if (local_58 < local_68) goto LAB_0040e110;
          }
          iVar25 = 0;
          if ((byte *)local_50 == (byte *)0x0) goto LAB_0040dfc1;
        }
        FUN_0040b890(local_34);
        FUN_0040b890((undefined4 *)local_38);
        FUN_0040b890((undefined4 *)local_40);
        FUN_0040b890(puVar13);
      } while( true );
    }
    local_14[4] = 0;
    local_14[5] = 0;
    *param_4 = uVar11;
    local_1c = uVar11;
    goto LAB_0040e65d;
  }
  if (uVar10 == 0) goto LAB_0040d560;
  local_20 = uVar10 + local_20;
  if (0 < (int)local_20) {
    FUN_0040b4c0((int)local_14,uVar11 - local_1c);
    goto LAB_0040d560;
  }
  if (-2 < (int)local_20) {
    local_20 = 1;
    local_14[4] = 1;
    local_14[5] = 1;
    goto LAB_0040d560;
  }
  local_14[4] = 0;
  local_14[5] = 0;
  *param_4 = uVar11;
  if (local_a4 != 0) goto LAB_0040e65d;
  pbVar17 = (byte *)((uint)(0 < (int)local_14[4]) * 2 | 0x50);
  goto LAB_0040d3f6;
  while (uVar10 = *puVar20, puVar20 = puVar20 + 1, uVar10 == 0xffffffff) {
LAB_0040e96b:
    if (local_14 + 5 + ((int)local_20 >> 5) <= puVar20) {
      if (((local_20 & 0x1f) == 0) || ((-1 << (sbyte)(local_20 & 0x1f) | *puVar20) == 0xffffffff)) {
        local_14[4] = 1;
        local_14[5] = 1;
        local_20 = 1;
        local_1c = (uVar2 - 1) + uVar11;
        local_24 = (byte *)0x21;
        uVar11 = (uint)(byte *)local_50;
        local_50._0_4_ = (byte *)0;
        goto LAB_0040e13b;
      }
      break;
    }
  }
  local_24 = (byte *)0x11;
  if ((*(byte *)(local_14 + 5) & 1) != 0) {
LAB_0040ec85:
    local_14 = FUN_0040c740(local_14);
    uVar11 = 0x1f;
    if (local_14[local_14[4] + 4] != 0) {
      for (; (uint)local_14[local_14[4] + 4] >> uVar11 == 0; uVar11 = uVar11 - 1) {
      }
    }
    if ((-local_20 & 0x1f) != (uVar11 ^ 0x1f)) {
      local_20 = local_20 + 1;
    }
    local_24 = (byte *)0x21;
    goto LAB_0040e120;
  }
  goto LAB_0040e179;
LAB_0040e110:
  local_24 = (byte *)((uint)local_24 | local_98);
  goto LAB_0040e120;
  while( true ) {
    piVar21 = piVar16 + 1;
    *piVar16 = -1;
    piVar16 = piVar21;
    if (local_14 + 5 + iVar25 <= piVar21) break;
LAB_0040eb04:
    if (*piVar16 != 0) {
      *piVar16 = *piVar16 + -1;
      break;
    }
  }
LAB_0040eb0f:
  local_24 = (byte *)0x11;
LAB_0040e120:
  if ((byte *)local_50 == (byte *)0x0) {
LAB_0040e12c:
    uVar11 = local_20;
    local_50._0_4_ = (byte *)0;
LAB_0040e13b:
    uVar10 = uVar2 - uVar11;
    if (uVar10 != 0) {
      if ((int)uVar10 < 1) {
        FUN_0040b4c0((int)local_14,uVar11 - uVar2);
      }
      else {
        local_14 = (undefined4 *)FUN_0040be30(local_14,uVar10);
      }
      local_1c = local_1c - uVar10;
    }
  }
LAB_0040e179:
  *param_4 = local_1c;
  FUN_0040b890(local_34);
  FUN_0040b890((undefined4 *)local_38);
  FUN_0040b890((undefined4 *)local_40);
  FUN_0040b890(puVar12);
  FUN_0040b890(puVar13);
  if ((int)param_3[2] < (int)local_1c) {
LAB_0040e1cf:
    FUN_0040b890(local_14);
    local_14 = (undefined4 *)0x0;
    piVar16 = _errno();
    *piVar16 = 0x22;
    uVar11 = param_3[3] & 3;
    if (uVar11 == 2) {
      if (local_7c != 0) goto LAB_0040e518;
    }
    else if (uVar11 == 3) {
      if (local_7c == 0) goto LAB_0040e518;
    }
    else if (uVar11 != 1) {
LAB_0040e518:
      local_24 = (byte *)0x11;
      *param_4 = param_3[2];
      uVar11 = *param_3;
      puVar20 = param_5 + ((int)(uVar11 + 0x1f) >> 5);
      if (param_5 < puVar20) {
        *param_5 = 0xffffffff;
        if (param_5 + 1 < puVar20) {
          puVar18 = param_5 + 1;
          if ((~(uint)param_5 + (int)puVar20 >> 2 & 1) != 0) {
            puVar18 = param_5 + 2;
            param_5[1] = 0xffffffff;
            if (puVar20 <= puVar18) goto LAB_0040e594;
          }
          do {
            *puVar18 = 0xffffffff;
            puVar19 = puVar18 + 2;
            puVar18[1] = 0xffffffff;
            puVar18 = puVar19;
          } while (puVar19 < puVar20);
        }
      }
LAB_0040e594:
      uVar11 = uVar11 & 0x1f;
      if (uVar11 != 0) {
        puVar20[-1] = puVar20[-1] >> (-(char)uVar11 & 0x1fU);
      }
      goto LAB_0040e264;
    }
    local_24 = (byte *)0xa3;
    memset(param_5,0,((((int)uVar2 >> 5) + 1) - (uint)((uVar2 & 0x1f) == 0)) * 4);
    *param_4 = param_3[2] + 1;
  }
LAB_0040e264:
  if ((byte *)local_50 != (byte *)0x0) {
    if (local_a4 == 0) {
      pbVar17 = (byte *)((uint)(0 < (int)local_14[4]) * 2 | (uint)local_24 & 0xfffffff8);
      if (((uint)local_24 & 0x30) == 0) {
        local_24 = pbVar17;
      }
      else {
LAB_0040d3f6:
        local_24 = (byte *)((uint)pbVar17 | 0x40);
        piVar16 = _errno();
        *piVar16 = 0x22;
      }
    }
    else {
LAB_0040e65d:
      local_14[4] = 0;
      local_24 = (byte *)0x50;
      piVar16 = _errno();
      *piVar16 = 0x22;
    }
  }
LAB_0040d08c:
  if (param_2 != (int *)0x0) {
    *param_2 = (int)local_18;
  }
  if (local_7c != 0) {
    local_24 = (byte *)((uint)local_24 | 8);
  }
LAB_0040d0af:
  if (local_14 != (undefined4 *)0x0) {
    FUN_00410140(param_5,uVar2,(int)local_14);
    FUN_0040b890(local_14);
  }
  return local_24;
}

