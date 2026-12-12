cask "zunder" do
  arch arm: "arm64"

  version "0.6.0"
  sha256 "cea1fa626c45ba81649b6d060ceca32d4eac37afd8c2f960f352da6f2dab68fa"

  url "https://github.com/elyesghazel/zunder/releases/download/v#{version}/zunder-#{version}-macos-#{arch}.dmg"
  name "zunder"
  desc "Terminal-styled keyboard launcher with search, calculator and clipboard history"
  homepage "https://github.com/elyesghazel/zunder"

  livecheck do
    url :url
    strategy :github_latest
  end

  depends_on arch: :arm64
  depends_on macos: ">= :monterey"

  app "zunder.app"
  binary "#{appdir}/zunder.app/Contents/MacOS/zunder"

  zap trash: [
    "~/.config/zunder",
    "~/.local/share/zunder",
  ]

  caveats <<~EOS
    zunder is not notarized by Apple, so macOS blocks the first start.
    Either open System Settings > Privacy & Security and click "Open Anyway",
    or run once:
      xattr -dr com.apple.quarantine /Applications/zunder.app

    Option+Space opens zunder. Apple Silicon only.
  EOS
end
