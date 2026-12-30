cask "misty" do
  arch arm: "aarch64", intel: "x64"

  version "0.1.0"
  sha256 arm:   :no_check,
         intel: :no_check

  url "https://github.com/misty-org/misty/releases/download/misty-v#{version}/Misty_#{version}_#{arch}.dmg"
  name "Misty"
  desc "Build together with AI agents, Bots, and live Spaces"
  homepage "https://mistysys.com"

  livecheck do
    url :url
    strategy :github_latest
    regex(/^misty-v?(\d+(?:\.\d+)+(?:-[0-9A-Za-z.-]+)?)$/i)
  end

  depends_on macos: ">= :sonoma"

  app "Misty.app"

  zap trash: [
    "~/Library/Application Support/com.mistysys.desktop",
    "~/Library/Caches/com.mistysys.desktop",
    "~/Library/Preferences/com.mistysys.desktop.plist",
  ]
end
