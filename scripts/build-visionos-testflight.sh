#!/usr/bin/env bash
#
# DarkNightVision（visionOS 版）をアーカイブし、App Store Connect / TestFlight 向けに書き出す。
# Action: mem_1ChjKXzbsZ1NnAaL8aZgZd (Decision: mem_1ChjK5XawJnDTwUYUY7sL2)
#
# 使い方:
#   scripts/build-visionos-testflight.sh --archive-only   # .xcarchive 生成まで検証（Apple Distribution 不要の unsigned も --unsigned で可）
#   scripts/build-visionos-testflight.sh                  # Archive + Export (.ipa 生成)
#   scripts/build-visionos-testflight.sh --upload         # さらに App Store Connect (TestFlight) へアップロード
#
set -euo pipefail

REPO_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
VISION_DIR="${REPO_ROOT}/visionos"
OUT_DIR="${REPO_ROOT}/dist/visionos"
ARCHIVE_PATH="${OUT_DIR}/DarkNightVision.xcarchive"
EXPORT_DIR="${OUT_DIR}/export"
EXPORT_PLIST="${VISION_DIR}/ExportOptions-visionOS-AppStore.plist"
ASC_APP_ID="${DARK_NIGHT_ASC_APP_ID:-6843615114}"

ARCHIVE_ONLY=0
UNSIGNED=0
UPLOAD=0

for arg in "$@"; do
    case "$arg" in
        --archive-only) ARCHIVE_ONLY=1 ;;
        --unsigned) UNSIGNED=1; ARCHIVE_ONLY=1 ;;
        --upload) UPLOAD=1 ;;
        *)
            echo "不明な引数: $arg" >&2
            echo "使用法: $0 [--archive-only|--unsigned|--upload]" >&2
            exit 2
            ;;
    esac
done

cd "${REPO_ROOT}"
CARGO_VERSION="$(sed -n 's/^version = "\(.*\)"/\1/p' "${REPO_ROOT}/Cargo.toml" | head -1)"
SHORT_VERSION="${CARGO_VERSION:-0.1.0}"
BUILD_VERSION="$(git rev-list --count HEAD)"

echo "==> [1/3] Slang MSL + 3層 AppIcon + Rust night-ffi + Xcode プロジェクトを更新"
"${REPO_ROOT}/scripts/build-visionos-rust.sh"

rm -rf "${ARCHIVE_PATH}" "${EXPORT_DIR}"
mkdir -p "${OUT_DIR}"

SIGN_ARGS=(-allowProvisioningUpdates)
if [ "$UNSIGNED" = "1" ]; then
    SIGN_ARGS=(CODE_SIGNING_ALLOWED=NO)
fi

echo "==> [2/3] visionOS Release Archive を作成 (v${SHORT_VERSION}, build ${BUILD_VERSION})"
xcodebuild archive \
    -project "${VISION_DIR}/DarkNightVision.xcodeproj" \
    -scheme DarkNightVision \
    -configuration Release \
    -destination "generic/platform=visionOS" \
    -archivePath "${ARCHIVE_PATH}" \
    MARKETING_VERSION="${SHORT_VERSION}" \
    CURRENT_PROJECT_VERSION="${BUILD_VERSION}" \
    "${SIGN_ARGS[@]}" \
    -quiet

echo "==> Archive 完成: ${ARCHIVE_PATH}"

if [ "$ARCHIVE_ONLY" = "1" ]; then
    exit 0
fi

DIST_CERT="$(security find-identity -v -p codesigning 2>/dev/null \
    | grep -E '"Apple Distribution:.*\(3EQKG4B352\)"' | head -1 || true)"
if [ -z "${DIST_CERT}" ]; then
    cat >&2 <<'GUIDE'
Keychain に `Apple Distribution` 証明書（Team: 3EQKG4B352）が見つかりません。
Xcode → Settings → Accounts → Manage Certificates から `Apple Distribution` を追加し、
App Store Connect に Bundle ID `tech.anycreative.darknight` の App レコード（visionOS プラットフォーム追加済み）を作成してから再実行してください。
（生成済みの `dist/visionos/DarkNightVision.xcarchive` は Xcode Organizer からも直接 Distribute App 可能です）
GUIDE
    exit 1
fi

echo "==> [3/3] App Store Connect 用 IPA をエクスポート"
xcodebuild -exportArchive \
    -archivePath "${ARCHIVE_PATH}" \
    -exportOptionsPlist "${EXPORT_PLIST}" \
    -exportPath "${EXPORT_DIR}" \
    -allowProvisioningUpdates

IPA_FILE="$(find "${EXPORT_DIR}" -maxdepth 1 -name '*.ipa' | head -1)"
if [ -z "${IPA_FILE}" ] || [ ! -f "${IPA_FILE}" ]; then
    echo "IPA ファイルが生成されませんでした: ${EXPORT_DIR}" >&2
    exit 1
fi
echo "==> IPA 完成: ${IPA_FILE}"

if [ "$UPLOAD" = "1" ]; then
    echo "==> TestFlight (App Store Connect App ID: ${ASC_APP_ID}) へアップロード中..."
    if command -v asc >/dev/null 2>&1; then
        asc --no-telemetry builds upload \
            --app "${ASC_APP_ID}" \
            --ipa "${IPA_FILE}" \
            --verify-timeout 90s \
            --if-exists skip
    elif [ -n "${ASC_API_KEY_ID:-}" ] && [ -n "${ASC_API_ISSUER_ID:-}" ]; then
        xcrun altool --upload-package "${IPA_FILE}" \
            --type visionos \
            --apiKey "${ASC_API_KEY_ID}" \
            --apiIssuer "${ASC_API_ISSUER_ID}"
    else
        cat >&2 <<GUIDE
asc CLI または ASC_API_KEY_ID / ASC_API_ISSUER_ID が未設定のためアップロード手前で停止しました。
Transporter アプリで ${IPA_FILE} を送信するか、以下で再実行してください:
  ASC_API_KEY_ID=<KeyID> ASC_API_ISSUER_ID=<IssuerID> scripts/build-visionos-testflight.sh --upload
GUIDE
        exit 1
    fi
fi
