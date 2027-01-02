#!/usr/bin/env bash
#
# DarkNight.app（macOS 版）をビルド・署名・パッケージングする。
# Action: mem_1ChjKXzbsZ1NnAaL8aZgZd (Decision: mem_1ChjK5XawJnDTwUYUY7sL2)
#
# 使い方:
#   scripts/build-app.sh               # ./dist/DarkNight.app を組む（日常開発用・非 Sandbox）
#   scripts/build-app.sh --install     # /Applications/DarkNight.app へ配置
#   scripts/build-app.sh --run         # ビルドしてそのまま起動
#   scripts/build-app.sh --reinstall   # 起動中を終了 → ビルド → /Applications 差し替え → 起動
#   scripts/build-app.sh --sandbox     # App Sandbox ON (scripts/DarkNight.entitlements) で署名検証用バンドルを組む
#   scripts/build-app.sh --dist        # Developer ID 公証 + staple + DMG を作成
#   scripts/build-app.sh --mas         # Mac App Store / TestFlight 向け App Sandbox ON + .pkg を作成
#   scripts/build-app.sh --testflight  # --mas + App Store Connect (TestFlight) へアップロード
#
set -euo pipefail

REPO_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
DIST="${REPO_ROOT}/dist"
APP="${DIST}/DarkNight.app"
CONTENTS="${APP}/Contents"
ENTITLEMENTS="${REPO_ROOT}/scripts/DarkNight.entitlements"
MAS_ENTITLEMENTS="${REPO_ROOT}/scripts/DarkNight-MAS.entitlements"
TARGET_DIR="${CARGO_TARGET_DIR:-${REPO_ROOT}/target}"
ASC_APP_ID="${DARK_NIGHT_ASC_APP_ID:-6843615114}"
DEFAULT_MAS_PROFILE="${HOME}/.config/anycreative-signing/darknight-macos.provisionprofile"

resolve_slangc() {
    if [ -n "${SLANGC:-}" ]; then echo "${SLANGC}"; return; fi
    if command -v slangc >/dev/null 2>&1; then command -v slangc; return; fi
    if [ -x "/Applications/kitty.app/Contents/MacOS/slangc" ]; then
        echo "/Applications/kitty.app/Contents/MacOS/slangc"
        return
    fi
    echo "slangc"
}

notary_profile() {
    if [ -n "${DARK_NIGHT_NOTARY_PROFILE:-}" ]; then echo "${DARK_NIGHT_NOTARY_PROFILE}"; return; fi
    for p in dark-night ladyland lnx midistage; do
        if xcrun notarytool history --keychain-profile "$p" >/dev/null 2>&1; then echo "$p"; return; fi
    done
    echo "dark-night"
}

INSTALL=0
RUN=0
REINSTALL=0
SANDBOX=0
MAKE_DIST=0
MAS=0
TESTFLIGHT=0

for arg in "$@"; do
    case "$arg" in
        --install) INSTALL=1 ;;
        --run) RUN=1 ;;
        --reinstall) REINSTALL=1; INSTALL=1; RUN=1 ;;
        --sandbox) SANDBOX=1 ;;
        --dist) MAKE_DIST=1 ;;
        --mas) MAS=1; SANDBOX=1 ;;
        --testflight) TESTFLIGHT=1; MAS=1; SANDBOX=1 ;;
        *)
            echo "不明な引数: $arg" >&2
            echo "使用法: $0 [--install|--run|--reinstall|--sandbox|--dist|--mas|--testflight]" >&2
            exit 2
            ;;
    esac
done

if [ "$MAS" = "1" ] && { [ "$INSTALL" = "1" ] || [ "$RUN" = "1" ] || [ "$REINSTALL" = "1" ] || [ "$MAKE_DIST" = "1" ]; }; then
    echo "--mas / --testflight は --install / --reinstall / --run / --dist と併用できません" >&2
    exit 2
fi

if [ "$MAS" = "1" ]; then
    if [ -z "${DARK_NIGHT_PROVISION_PROFILE:-}" ] && [ -f "${DEFAULT_MAS_PROFILE}" ]; then
        DARK_NIGHT_PROVISION_PROFILE="${DEFAULT_MAS_PROFILE}"
    fi
    MAS_APP_IDENTITY="${DARK_NIGHT_MAS_APP_IDENTITY:-$(security find-identity -v -p basic 2>/dev/null \
        | grep -E '"(3rd Party Mac Developer Application|Apple Distribution):.*\(3EQKG4B352\)"' \
        | head -1 | sed -E 's/.*"(.*)"/\1/' || true)}"
    MAS_PKG_IDENTITY="${DARK_NIGHT_MAS_PKG_IDENTITY:-$(security find-identity -v -p basic 2>/dev/null \
        | grep -E '"(3rd Party Mac Developer Installer|Mac Installer Distribution):.*\(3EQKG4B352\)"' \
        | head -1 | sed -E 's/.*"(.*)"/\1/' || true)}"

    if [ -z "$MAS_APP_IDENTITY" ] || [ -z "$MAS_PKG_IDENTITY" ] || [ -z "${DARK_NIGHT_PROVISION_PROFILE:-}" ] || [ ! -f "${DARK_NIGHT_PROVISION_PROFILE:-}" ]; then
        cat >&2 <<'GUIDE'
Mac App Store / TestFlight ビルドの前提（配布証明書または Provisioning Profile）が不足しています（Team: 3EQKG4B352）。
1. Xcode → Settings → Accounts → Manage Certificates から以下の 2 枚を作成・取得してください:
   - Apple Distribution（または Mac App Distribution）
   - Mac Installer Distribution
2. Apple Developer Portal / App Store Connect にて Bundle ID `tech.anycreative.darknight`
   （App Group `3EQKG4B352.tech.anycreative.lnx` 有効）の Mac App Store Provisioning Profile を発行し、
   `DARK_NIGHT_PROVISION_PROFILE=/path/to/profile.provisionprofile` を指定してください。
※ ローカルでの App Sandbox 実機検証は `scripts/build-app.sh --sandbox` で今すぐ実行できます。
GUIDE
        exit 1
    fi
fi

if [ "$REINSTALL" = "1" ]; then
    if pgrep -f "/DarkNight.app/Contents/MacOS/dark-night" >/dev/null 2>&1; then
        echo "==> 起動中の DarkNight.app を終了"
        pkill -TERM -f "/DarkNight.app/Contents/MacOS/dark-night" || true
        for _ in $(seq 1 20); do
            pgrep -f "/DarkNight.app/Contents/MacOS/dark-night" >/dev/null 2>&1 || break
            sleep 0.25
        done
    fi
fi

cd "${REPO_ROOT}"
CARGO_VERSION="$(sed -n 's/^version = "\(.*\)"/\1/p' "${REPO_ROOT}/Cargo.toml" | head -1)"
SHORT_VERSION="${CARGO_VERSION:-0.1.0}"
BUILD_VERSION="$(git rev-list --count HEAD)"
BUILD_COMMIT="$(git rev-parse --short HEAD)"

echo "==> [1/5] Rust コア (night-ffi) & SwiftUI (CreoUI) release ビルド (v${SHORT_VERSION}, build ${BUILD_VERSION}.${BUILD_COMMIT})"
if [ "$MAS" = "1" ]; then
    MACOSX_DEPLOYMENT_TARGET=15.0 CARGO_TARGET_DIR="${TARGET_DIR}" cargo build --release -p night-ffi
else
    MACOSX_DEPLOYMENT_TARGET=15.0 CARGO_TARGET_DIR="${TARGET_DIR}" cargo build --release -p night-ffi -p dark-night
    CLI_BINARY="${TARGET_DIR}/release/dark-night"
    test -x "${CLI_BINARY}" || { echo "CLI バイナリが見つかりません: ${CLI_BINARY}" >&2; exit 1; }
fi
test -f "${TARGET_DIR}/release/libnight_ffi.a" || { echo "libnight_ffi.a が見つかりません: ${TARGET_DIR}/release/libnight_ffi.a" >&2; exit 1; }

MACOSX_DEPLOYMENT_TARGET=15.0 swift build -c release --package-path "${REPO_ROOT}/macos"
BINARY="${REPO_ROOT}/macos/.build/release/DarkNightMac"
test -x "${BINARY}" || { echo "バイナリが見つかりません: ${BINARY}" >&2; exit 1; }

echo "==> [2/5] Khronos Slang シェーダを事前 MSL コンパイル（App Sandbox 内での外部 slangc 依存を排除）"
SLANGC_BIN="$(resolve_slangc)"
rm -rf "${APP}"
mkdir -p "${CONTENTS}/MacOS" "${CONTENTS}/Resources/shaders"
"${SLANGC_BIN}" "${REPO_ROOT}/shaders/bunker_scene.slang" -target metal > "${CONTENTS}/Resources/shaders/bunker_scene.msl"
"${SLANGC_BIN}" "${REPO_ROOT}/shaders/hdr_post.slang" -target metal > "${CONTENTS}/Resources/shaders/hdr_post.msl"

echo "==> [3/5] 同梱アセット（clubs / patterns / stories）と実行バイナリを配置"
cp "${BINARY}" "${CONTENTS}/MacOS/dark-night"
chmod +x "${CONTENTS}/MacOS/dark-night"
if [ "$MAS" != "1" ]; then
    cp "${CLI_BINARY}" "${CONTENTS}/MacOS/dark-night-cli"
    chmod +x "${CONTENTS}/MacOS/dark-night-cli"
fi
cp -R "${REPO_ROOT}/clubs" "${CONTENTS}/Resources/clubs"
cp -R "${REPO_ROOT}/patterns" "${CONTENTS}/Resources/patterns"
mkdir -p "${CONTENTS}/Resources/stories"
cp "${REPO_ROOT}/stories/bunker_session.kdl" "${CONTENTS}/Resources/stories/"
cp "${REPO_ROOT}/stories/showcase_32s.kdl" "${CONTENTS}/Resources/stories/"

if [ -n "${DARK_NIGHT_PROVISION_PROFILE:-}" ]; then
    test -f "${DARK_NIGHT_PROVISION_PROFILE}" || {
        echo "指定された Provisioning Profile が見つかりません: ${DARK_NIGHT_PROVISION_PROFILE}" >&2
        exit 1
    }
    cp "${DARK_NIGHT_PROVISION_PROFILE}" "${CONTENTS}/embedded.provisionprofile"
fi

echo "==> [4/5] AppIcon.icns と Info.plist を生成"
TMP_ICON_DIR="$(mktemp -d)"
ICONSET="${TMP_ICON_DIR}/DarkNight.iconset"
swift "${REPO_ROOT}/scripts/make-appicon.swift" macos "${ICONSET}"
iconutil -c icns "${ICONSET}" -o "${CONTENTS}/Resources/AppIcon.icns"
rm -rf "${TMP_ICON_DIR}"

cat > "${CONTENTS}/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>CFBundleName</key><string>DarkNight</string>
    <key>CFBundleDisplayName</key><string>DarkNight</string>
    <key>CFBundleIdentifier</key><string>tech.anycreative.darknight</string>
    <key>CFBundleExecutable</key><string>dark-night</string>
    <key>CFBundleIconFile</key><string>AppIcon</string>
    <key>CFBundlePackageType</key><string>APPL</string>
    <key>CFBundleInfoDictionaryVersion</key><string>6.0</string>
    <key>CFBundleShortVersionString</key><string>${SHORT_VERSION}</string>
    <key>CFBundleVersion</key><string>${BUILD_VERSION}</string>
    <key>DarkNightCommit</key><string>${BUILD_COMMIT}</string>
    <key>LSMinimumSystemVersion</key><string>15.0</string>
    <key>LSApplicationCategoryType</key><string>public.app-category.music</string>
    <key>ITSAppUsesNonExemptEncryption</key><false/>
    <key>NSHighResolutionCapable</key><true/>
    <key>NSPrincipalClass</key><string>NSApplication</string>
    <key>NSSupportsAutomaticTermination</key><false/>
    <key>NSSupportsSuddenTermination</key><false/>
    <key>NSLocalNetworkUsageDescription</key><string>DarkNight connects to Club Field, FloorBurst, lnx, and Apple Vision Pro over your local studio network for real-time spatial performance.</string>
</dict>
</plist>
PLIST

echo "==> [5/5] コード署名"
find "${CONTENTS}/Resources" -name '.DS_Store' -delete 2>/dev/null || true
xattr -cr "${APP}"

if [ "$MAS" = "1" ]; then
    echo "    Mac App Store 署名 (+ App Sandbox + MAS Entitlements): ${MAS_APP_IDENTITY}"
    codesign --force --options runtime --timestamp \
        --entitlements "${MAS_ENTITLEMENTS}" \
        --sign "${MAS_APP_IDENTITY}" "${CONTENTS}/MacOS/dark-night"
    codesign --force --options runtime --timestamp \
        --entitlements "${MAS_ENTITLEMENTS}" \
        --sign "${MAS_APP_IDENTITY}" "${APP}"
    codesign --verify --deep --strict --verbose=1 "${APP}" 2>&1 | sed 's/^/    /'
else
    DEV_ID="${DARK_NIGHT_SIGN_IDENTITY:-$(security find-identity -v -p codesigning 2>/dev/null \
        | grep "Developer ID Application" | head -1 | sed -E 's/.*"(.*)"/\1/' || true)}"
    ENT_ARGS=()
    if [ "$SANDBOX" = "1" ]; then
        ENT_ARGS=(--entitlements "${ENTITLEMENTS}")
        echo "    App Sandbox Entitlements: ON (${ENTITLEMENTS})"
    fi

    if [ -n "${DEV_ID}" ] && [ "${DEV_ID}" != "-" ]; then
        echo "    Developer ID + Hardened Runtime: ${DEV_ID}"
        codesign --force --options runtime --timestamp ${ENT_ARGS[@]+"${ENT_ARGS[@]}"} \
            --sign "${DEV_ID}" "${CONTENTS}/MacOS/dark-night-cli"
        codesign --force --options runtime --timestamp ${ENT_ARGS[@]+"${ENT_ARGS[@]}"} \
            --sign "${DEV_ID}" "${CONTENTS}/MacOS/dark-night"
        codesign --force --options runtime --timestamp ${ENT_ARGS[@]+"${ENT_ARGS[@]}"} \
            --sign "${DEV_ID}" "${APP}"
        codesign --verify --deep --strict --verbose=1 "${APP}" 2>&1 | sed 's/^/    /'
    else
        echo "    ad-hoc 署名"
        codesign --force ${ENT_ARGS[@]+"${ENT_ARGS[@]}"} --sign - "${CONTENTS}/MacOS/dark-night-cli"
        codesign --force ${ENT_ARGS[@]+"${ENT_ARGS[@]}"} --sign - "${CONTENTS}/MacOS/dark-night"
        codesign --force ${ENT_ARGS[@]+"${ENT_ARGS[@]}"} --sign - "${APP}"
        codesign --verify --deep --strict "${APP}"
    fi
fi

touch "${APP}"
echo "==> 完成: ${APP} (v${SHORT_VERSION} / build ${BUILD_VERSION}.${BUILD_COMMIT})"

if [ "$MAS" = "1" ]; then
    PKG="${DIST}/DarkNight-${SHORT_VERSION}-b${BUILD_VERSION}.pkg"
    rm -f "${PKG}"
    echo "==> Mac App Store / TestFlight インストーラパッケージ (.pkg) を生成"
    productbuild --component "${APP}" /Applications --sign "${MAS_PKG_IDENTITY}" "${PKG}"
    echo "==> 生成完了: ${PKG}"

    if [ "$TESTFLIGHT" = "1" ]; then
        echo "==> TestFlight (App Store Connect App ID: ${ASC_APP_ID}) へアップロード中..."
        if command -v asc >/dev/null 2>&1; then
            asc --no-telemetry builds upload \
                --app "${ASC_APP_ID}" \
                --pkg "${PKG}" \
                --version "${SHORT_VERSION}" \
                --build-number "${BUILD_VERSION}" \
                --verify-timeout 90s \
                --if-exists skip
        elif [ -n "${ASC_API_KEY_ID:-}" ] && [ -n "${ASC_API_ISSUER_ID:-}" ]; then
            xcrun altool --upload-package "${PKG}" \
                --type macos \
                --apiKey "${ASC_API_KEY_ID}" \
                --apiIssuer "${ASC_API_ISSUER_ID}"
        else
            cat >&2 <<GUIDE
asc CLI または App Store Connect API キー環境変数が未設定のため、アップロード手前で停止しました。
生成済みの ${PKG} を Transporter アプリでドロップするか、以下を指定して再実行してください:
  ASC_API_KEY_ID=<KeyID> ASC_API_ISSUER_ID=<IssuerID> scripts/build-app.sh --testflight
GUIDE
            exit 1
        fi
    fi
fi

if [ "$MAKE_DIST" = "1" ]; then
    DEV_ID="${DARK_NIGHT_SIGN_IDENTITY:-$(security find-identity -v -p codesigning 2>/dev/null \
        | grep "Developer ID Application" | head -1 | sed -E 's/.*"(.*)"/\1/' || true)}"
    if [ -z "${DEV_ID}" ] || [ "${DEV_ID}" = "-" ]; then
        echo "配布（--dist）には Developer ID Application 証明書が必要です" >&2
        exit 1
    fi
    PROFILE="$(notary_profile)"
    if ! xcrun notarytool history --keychain-profile "${PROFILE}" >/dev/null 2>&1; then
        echo "公証プロファイル '${PROFILE}' が未登録です:" >&2
        echo "  xcrun notarytool store-credentials \"${PROFILE}\" --apple-id <Apple ID> --team-id 3EQKG4B352 --password <アプリ用パスワード>" >&2
        exit 1
    fi
    ZIP="${DIST}/DarkNight-${SHORT_VERSION}.zip"
    ditto -c -k --keepParent "${APP}" "${ZIP}"
    xcrun notarytool submit "${ZIP}" --keychain-profile "${PROFILE}" --wait
    xcrun stapler staple "${APP}"
    rm -f "${ZIP}"

    DMG="${DIST}/DarkNight-${SHORT_VERSION}.dmg"
    STAGE="$(mktemp -d)/DarkNight"
    mkdir -p "${STAGE}"
    cp -R "${APP}" "${STAGE}/"
    ln -s /Applications "${STAGE}/Applications"
    rm -f "${DMG}"
    hdiutil create -volname "DarkNight" -srcfolder "${STAGE}" -ov -format UDZO "${DMG}" >/dev/null
    rm -rf "$(dirname "${STAGE}")"
    codesign --sign "${DEV_ID}" --timestamp "${DMG}"
    xcrun notarytool submit "${DMG}" --keychain-profile "${PROFILE}" --wait
    xcrun stapler staple "${DMG}"
    echo "==> 公証済み DMG 完成: ${DMG}"
fi

if [ "$INSTALL" = "1" ]; then
    echo "==> /Applications/DarkNight.app へインストール"
    rm -rf "/Applications/DarkNight.app"
    ditto "${APP}" "/Applications/DarkNight.app"
fi

if [ "$RUN" = "1" ]; then
    if [ "$INSTALL" = "1" ]; then
        open "/Applications/DarkNight.app"
    else
        open "${APP}"
    fi
fi
