#!/usr/bin/env sh
# Fonts for Korean, Japanese and Chinese text, made from the Mac's own. exevery-core
# makes them (container/fonts_cjk.rs), runs this for a Windows environment
# (container/fonts.rs) and writes the font values of system.reg itself.
#
#   cjk-font-fix.sh [<Windows environment>]     default: $WINEPREFIX

# The CJK script whose faces stand in for the Windows UI fonts (Tahoma, Segoe UI,
# Microsoft Sans Serif), or "neutral". No language is assumed: without a CJK locale
# Wine's own UI fonts are used. The caller (exevery-core) passes EXEVERY_HOST_LANG.
exevery_ui_script() {
  case "$(printf '%s' "${EXEVERY_HOST_LANG:-${LC_ALL:-${LANG:-}}}" | tr '[:upper:]' '[:lower:]')" in
    ja*) echo ja ;;
    zh_tw*|zh-tw*|zh_hk*|zh-hk*|*hant*) echo zh-tw ;;
    zh*) echo zh-cn ;;
    ko*) echo ko ;;
    *) echo neutral ;;
  esac
}

exevery_provision_cjk_fonts() {
  _fonts_dir="$1"
  _cache_dir="$2"
  _ui_script="$(exevery_ui_script)"
  _ui_dir="$_cache_dir/ui-$_ui_script"
  mkdir -p "$_fonts_dir" 2>/dev/null || true
  if [ -f "/System/Library/Fonts/AppleSDGothicNeo.ttc" ] && [ ! -f "$_fonts_dir/AppleSDGothicNeo.ttc" ]; then
    cp -c "/System/Library/Fonts/AppleSDGothicNeo.ttc" "$_fonts_dir/AppleSDGothicNeo.ttc" 2>/dev/null \
      || cp -f "/System/Library/Fonts/AppleSDGothicNeo.ttc" "$_fonts_dir/AppleSDGothicNeo.ttc" 2>/dev/null || true
  fi
  for _kr_ttf in malgun.ttf malgunbd.ttf malgunsl.ttf yugothl.ttf msyhl.ttf msjhl.ttf gulim.ttf gulimche.ttf dotum.ttf dotumche.ttf batang.ttf meiryo.ttf meiryob.ttf msgothic.ttf mspgothic.ttf msuigothic.ttf yugothic.ttf yugothb.ttf msyh.ttf msyhbd.ttf simsun.ttf nsimsun.ttf simhei.ttf msjh.ttf msjhbd.ttf mingliu.ttf pmingliu.ttf; do
    if [ -f "$_cache_dir/$_kr_ttf" ]; then
      cp -c "$_cache_dir/$_kr_ttf" "$_fonts_dir/$_kr_ttf" 2>/dev/null \
        || cp -f "$_cache_dir/$_kr_ttf" "$_fonts_dir/$_kr_ttf" 2>/dev/null || true
    fi
  done
  # Windows names these families' files .ttc (msyh.ttc, YuGothR.ttc), and
  # programs that open a font by file name ask for those names.
  for _alias in msyh.ttc:msyh.ttf msyhbd.ttc:msyhbd.ttf msyhl.ttc:msyhl.ttf msjh.ttc:msjh.ttf msjhbd.ttc:msjhbd.ttf msjhl.ttc:msjhl.ttf yugothr.ttc:yugothic.ttf yugothb.ttc:yugothb.ttf yugothl.ttc:yugothl.ttf; do
    _alias_src="$_cache_dir/${_alias#*:}"
    _alias_dst="$_fonts_dir/${_alias%%:*}"
    if [ -f "$_alias_src" ] && ! cmp -s "$_alias_src" "$_alias_dst" 2>/dev/null; then
      cp -c "$_alias_src" "$_alias_dst" 2>/dev/null || cp -f "$_alias_src" "$_alias_dst" 2>/dev/null || true
    fi
  done
  for _ui_ttf in tahoma.ttf tahomabd.ttf micross.ttf segoeui.ttf segoeuib.ttf segoeuil.ttf segoeuisl.ttf; do
    if [ "$_ui_script" != neutral ]; then
      if [ -f "$_ui_dir/$_ui_ttf" ]; then
        cp -c "$_ui_dir/$_ui_ttf" "$_fonts_dir/$_ui_ttf" 2>/dev/null \
          || cp -f "$_ui_dir/$_ui_ttf" "$_fonts_dir/$_ui_ttf" 2>/dev/null || true
      fi
      continue
    fi
    # Neutral: Wine's own UI fonts. Older prefixes can hold a CJK stand-in here;
    # remove it only when it is byte-identical to one made by this script.
    [ -f "$_fonts_dir/$_ui_ttf" ] || continue
    for _made in "$_cache_dir/$_ui_ttf" "$_cache_dir"/ui-*/"$_ui_ttf"; do
      if [ -f "$_made" ] && cmp -s "$_made" "$_fonts_dir/$_ui_ttf"; then
        rm -f "$_fonts_dir/$_ui_ttf" 2>/dev/null || true
        break
      fi
    done
  done
  touch "$_cache_dir/.exevery-cjk-fonts-v6-ready" 2>/dev/null || true
}

exevery_apply_cjk_fonts() {
  _prefix="${1:-${WINEPREFIX:-${EXEVERY_PREFIX_DIR:-}}}"
  [ -n "$_prefix" ] || return 0
  export FREETYPE_PROPERTIES="${FREETYPE_PROPERTIES:-truetype:interpreter-version=40 cff:no-stem-darkening=0 autofitter:warping=1}"
  _fonts_dir="$_prefix/drive_c/windows/Fonts"
  mkdir -p "$_fonts_dir" 2>/dev/null || true

  _data_dir=""
  if [ -n "${EXEVERY_INSTANCE_DIR:-}" ]; then
    _data_dir="$(dirname "$(dirname "$EXEVERY_INSTANCE_DIR")")"
  elif [ -d "$(dirname "$_prefix")/../.." ] && [ "$(basename "$(dirname "$(dirname "$_prefix")")")" = "instances" -o "$(basename "$(dirname "$(dirname "$_prefix")")")" = "containers" ]; then
    _data_dir="$(dirname "$(dirname "$(dirname "$_prefix")")")"
  fi
  _cache_dir="${_data_dir:-$(dirname "$_prefix")}/cache/korean-fonts-v6"
  exevery_provision_cjk_fonts "$_fonts_dir" "$_cache_dir"

  # The runtime is only read, never written: replacements go to the prefix's own
  # drive_c/windows/Fonts.
  for _fdir in \
    "${EXEVERY_METAL_RUNTIME_DIR:-}/wine/share/wine/fonts" \
    "${EXEVERY_METAL_RUNTIME_DIR:-}/share/wine/fonts"; do
    if [ -n "${EXEVERY_METAL_RUNTIME_DIR:-}" ] && [ -d "$_fdir" ]; then
      for _ttf in NanumGothic-Regular.ttf NanumGothic-Bold.ttf; do
        if [ -f "$_fdir/$_ttf" ] && [ ! -f "$_fonts_dir/$_ttf" ]; then
          cp -f "$_fdir/$_ttf" "$_fonts_dir/$_ttf" 2>/dev/null || true
        fi
      done
      if [ -f "$_fdir/NanumGothic-Regular.ttf" ] && [ ! -f "$_fonts_dir/NanumGothic.ttf" ]; then
        cp -f "$_fdir/NanumGothic-Regular.ttf" "$_fonts_dir/NanumGothic.ttf" 2>/dev/null || true
      fi
    fi
  done

  _sys_reg="$_prefix/system.reg"
  if [ ! -f "$_sys_reg" ]; then
    printf 'WINE REGISTRY Version 2\n;; All keys relative to \\\\Machine\n\n' > "$_sys_reg"
  fi

  _user_reg="$_prefix/user.reg"
  if [ ! -f "$_user_reg" ]; then
    printf 'WINE REGISTRY Version 2\n;; All keys relative to \\\\User\\\\S-1-5-21-0-0-0-1000\n\n' > "$_user_reg"
  fi
  if ! grep -Fq "# Exevery CJK ClearType Smoothing v6" "$_user_reg" 2>/dev/null; then
    cat >> "$_user_reg" <<'EOF_USER_REG'

# Exevery CJK ClearType Smoothing v6
[Control Panel\\Desktop] 1760000000
"FontSmoothing"="2"
"FontSmoothingType"=dword:00000002
"FontSmoothingGamma"=dword:00000578
"FontSmoothingOrientation"=dword:00000001
"LogPixels"=dword:000000c0

[Software\\Wine\\Mac Driver] 1760000000
"RetinaMode"="y"

[Software\\Fonts] 1760000000
"LogPixels"=dword:000000c0

[Software\\Microsoft\\Windows NT\\CurrentVersion\\FontDPI] 1760000000
"LogPixels"=dword:000000c0

[Software\\Wine\\Fonts] 1760000000
"DisableEmbeddedBitmaps"="Y"
"LogPixels"=dword:000000c0

# Exevery CJK Wine Font Replacements
[Software\\Wine\\Fonts\\Replacements] 1760000000
"Arial"="Malgun Gothic"
"Batang"="Batang"
"BatangChe"="Batang"
"Dotum"="Dotum"
"DotumChe"="DotumChe"
"Fixedsys"="GulimChe"
"Gulim"="Gulim"
"GulimChe"="GulimChe"
"Malgun Gothic"="Malgun Gothic"
"Microsoft Sans Serif"="Malgun Gothic"
"MS Gothic"="MS Gothic"
"MS PGothic"="MS PGothic"
"MS UI Gothic"="MS UI Gothic"
"MS Mincho"="MS PGothic"
"MS PMincho"="MS PGothic"
"Meiryo"="Meiryo"
"Yu Gothic"="Yu Gothic"
"Microsoft YaHei"="Microsoft YaHei"
"SimSun"="SimSun"
"NSimSun"="NSimSun"
"SimHei"="SimHei"
"Microsoft JhengHei"="Microsoft JhengHei"
"MingLiU"="MingLiU"
"PMingLiU"="PMingLiU"
"MS Shell Dlg"="Malgun Gothic"
"MS Shell Dlg 2"="Malgun Gothic"
"Segoe UI"="Malgun Gothic"
"System"="Malgun Gothic"
"Tahoma"="Malgun Gothic"
"굴림"="Gulim"
"굴림체"="GulimChe"
"돋움"="Dotum"
"돋움체"="DotumChe"
"바탕"="Batang"
"바탕체"="Batang"
"맑은 고딕"="Malgun Gothic"
"ＭＳ ゴシック"="MS Gothic"
"ＭＳ Ｐゴシック"="MS PGothic"
"ＭＳ 明朝"="MS PGothic"
"ＭＳ Ｐ明朝"="MS PGothic"
"メイリオ"="Meiryo"
"游ゴシック"="Yu Gothic"
"微软雅黑"="Microsoft YaHei"
"宋体"="SimSun"
"新宋体"="NSimSun"
"黑体"="SimHei"
"微軟正黑體"="Microsoft JhengHei"
"細明體"="MingLiU"
"新細明體"="PMingLiU"
"@MS Gothic"="MS Gothic"
"@ＭＳ ゴシック"="MS Gothic"
"@ＭＳ 明朝"="MS PGothic"
"@굴림체"="GulimChe"
EOF_USER_REG
  fi

  _userdef_reg="$_prefix/userdef.reg"
  if [ ! -f "$_userdef_reg" ]; then
    printf 'WINE REGISTRY Version 2\n;; All keys relative to \\\\User\\\\.Default\n\n' > "$_userdef_reg"
  fi
  if ! grep -Fq "# Exevery CJK ClearType Smoothing v6" "$_userdef_reg" 2>/dev/null; then
    cat >> "$_userdef_reg" <<'EOF_USERDEF_REG'

# Exevery CJK ClearType Smoothing v6
[Control Panel\\Desktop] 1760000000
"FontSmoothing"="2"
"FontSmoothingType"=dword:00000002
"FontSmoothingGamma"=dword:00000578
"FontSmoothingOrientation"=dword:00000001
"LogPixels"=dword:000000c0

[Software\\Wine\\Mac Driver] 1760000000
"RetinaMode"="y"

[Software\\Fonts] 1760000000
"LogPixels"=dword:000000c0

[Software\\Microsoft\\Windows NT\\CurrentVersion\\FontDPI] 1760000000
"LogPixels"=dword:000000c0
EOF_USERDEF_REG
  fi

  for _reg_f in "$_user_reg" "$_sys_reg" "$_userdef_reg" "$_prefix/.exevery-runtime-links/host-metal-compat.reg"; do
    if [ -f "$_reg_f" ]; then
      sed -e 's/"FontSmoothing"="0"/"FontSmoothing"="2"/g' \
          -e 's/"FontSmoothing"="1"/"FontSmoothing"="2"/g' \
          -e 's/"FontSmoothingType"=dword:00000000/"FontSmoothingType"=dword:00000002/g' \
          -e 's/"FontSmoothingType"=dword:00000001/"FontSmoothingType"=dword:00000002/g' \
          -e 's/"FontSmoothingGamma"=dword:00000000/"FontSmoothingGamma"=dword:00000578/g' \
          -e 's/"FontSmoothingOrientation"=dword:00000000/"FontSmoothingOrientation"=dword:00000001/g' \
          -e 's/"LogPixels"=dword:00000060/"LogPixels"=dword:000000c0/g' \
          -e 's/"LogPixels"=dword:00000078/"LogPixels"=dword:000000c0/g' \
          -e 's/"LogPixels"=dword:00000090/"LogPixels"=dword:000000c0/g' \
          -e 's/"RetinaMode"="n"/"RetinaMode"="y"/g' \
          -e 's/"RetinaMode"="N"/"RetinaMode"="y"/g' \
          -e 's/"RetinaMode"="0"/"RetinaMode"="y"/g' \
          -e 's/00,00,00,00,00,00,00,00,54,00,61,00,68,00,6f,00,6d,00,61,00/00,00,00,01,00,00,05,00,54,00,61,00,68,00,6f,00,6d,00,61,00/g' \
          -e 's/00,00,00,01,00,00,00,00,54,00,61,00,68,00,6f,00,6d,00,61,00/00,00,00,01,00,00,05,00,54,00,61,00,68,00,6f,00,6d,00,61,00/g' \
          -e 's/"MS Shell Dlg"="NanumGothic"/"MS Shell Dlg"="Malgun Gothic"/g' \
          -e 's/"MS Shell Dlg 2"="NanumGothic"/"MS Shell Dlg 2"="Malgun Gothic"/g' \
          -e 's/"Tahoma"="NanumGothic"/"Tahoma"="Malgun Gothic"/g' \
          -e 's/"Segoe UI"="NanumGothic"/"Segoe UI"="Malgun Gothic"/g' \
          -e 's/"Microsoft Sans Serif"="NanumGothic"/"Microsoft Sans Serif"="Malgun Gothic"/g' \
          -e 's/"MS Sans Serif"="NanumGothic"/"MS Sans Serif"="Malgun Gothic"/g' \
          -e 's/"Arial"="NanumGothic"/"Arial"="Malgun Gothic"/g' \
          -e 's/"System"="NanumGothic"/"System"="Malgun Gothic"/g' \
          -e 's/"Malgun Gothic"="NanumGothic"/"Malgun Gothic"="Malgun Gothic"/g' \
          -e 's/"Gulim"="NanumGothic"/"Gulim"="Gulim"/g' \
          -e 's/"GulimChe"="NanumGothic"/"GulimChe"="GulimChe"/g' \
          -e 's/"Dotum"="NanumGothic"/"Dotum"="Dotum"/g' \
          -e 's/"DotumChe"="NanumGothic"/"DotumChe"="DotumChe"/g' \
          -e 's/"Batang"="NanumGothic"/"Batang"="Batang"/g' \
          -e 's/"BatangChe"="NanumGothic"/"BatangChe"="Batang"/g' \
          -e 's/"맑은 고딕"="NanumGothic"/"맑은 고딕"="Malgun Gothic"/g' \
          -e 's/"굴림"="NanumGothic"/"굴림"="Gulim"/g' \
          -e 's/"굴림체"="NanumGothic"/"굴림체"="GulimChe"/g' \
          -e 's/"돋움"="NanumGothic"/"돋움"="Dotum"/g' \
          -e 's/"돋움체"="NanumGothic"/"돋움체"="DotumChe"/g' \
          -e 's/"바탕"="NanumGothic"/"바탕"="Batang"/g' \
          -e 's/"바탕체"="NanumGothic"/"바탕체"="Batang"/g' \
          -e 's/"Gungsuh"="NanumGothic"/"Gungsuh"="Batang"/g' \
          -e 's/"GungsuhChe"="NanumGothic"/"GungsuhChe"="Batang"/g' \
          -e 's/"\\xad74\\xb9bc"="NanumGothic"/"\\xad74\\xb9bc"="Gulim"/g' \
          -e 's/"\\xad74\\xb9bc\\xccb4"="NanumGothic"/"\\xad74\\xb9bc\\xccb4"="GulimChe"/g' \
          -e 's/"\\xb3cb\\xc6c0"="NanumGothic"/"\\xb3cb\\xc6c0"="Dotum"/g' \
          -e 's/"\\xb3cb\\xc6c0\\xccb4"="NanumGothic"/"\\xb3cb\\xc6c0\\xccb4"="DotumChe"/g' \
          -e 's/"\\xbc14\\xd0d5"="NanumGothic"/"\\xbc14\\xd0d5"="Batang"/g' \
          -e 's/"\\xbc14\\xd0d5\\xccb4"="NanumGothic"/"\\xbc14\\xd0d5\\xccb4"="Batang"/g' \
          -e 's/"\\xad81\\xc11c"="NanumGothic"/"\\xad81\\xc11c"="Batang"/g' \
          -e 's/"\\xad81\\xc11c\\xccb4"="NanumGothic"/"\\xad81\\xc11c\\xccb4"="Batang"/g' \
          -e 's/="NanumGothic"/="Malgun Gothic"/g' \
          "$_reg_f" > "$_reg_f.tmp.$$" 2>/dev/null && mv -f "$_reg_f.tmp.$$" "$_reg_f" 2>/dev/null || rm -f "$_reg_f.tmp.$$" 2>/dev/null || true
    fi
  done

  touch "$_prefix/.exevery-cjk-fonts-v6-ready" "$_fonts_dir/.exevery-cjk-fonts-v6-ready" 2>/dev/null || true
}

exevery_apply_cjk_fonts "${1:-}"
