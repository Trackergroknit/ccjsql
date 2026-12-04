# typed: false
# frozen_string_literal: true

# Candel v6.1.0 GA — Homebrew Cask (macOS Apple Silicon & Rosetta 2)
# Tap usage:
#   brew tap mahanytt/tap https://github.com/MahanYTT/candel
#   brew install --cask candel
cask "candel" do
  version "6.1.0"
  sha256 :no_check # Verified against https://github.com/MahanYTT/candel/releases/download/v6.1.0/SHA256SUMS.txt

  url "https://github.com/MahanYTT/candel/releases/download/v#{version}/Candel-macos-aarch64.dmg",
      verified: "github.com/MahanYTT/candel/"
  name "Candel"
  desc "Native Rust & WebGPU charting, L3 MBO quant, Macro Temporal RAG & FIX 4.4 terminal"
  homepage "https://candel.app/"

  livecheck do
    url :url
    strategy :github_latest
  end

  auto_updates true
  depends_on macos: ">= :monterey"

  app "Candel.app"
  binary "#{appdir}/Candel.app/Contents/MacOS/candel-desktop", target: "candel-desktop"

  zap trash: [
    "~/Library/Application Support/Candel",
    "~/Library/Caches/app.candel.desktop",
    "~/Library/Preferences/app.candel.desktop.plist",
    "~/Library/Saved Application State/app.candel.desktop.savedState",
  ]
end
