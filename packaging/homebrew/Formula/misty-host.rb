class MistyHost < Formula
  desc "Misty headless host & CLI for agents, worktrees, and paired devices"
  homepage "https://mistysys.com"
  version "0.1.0"
  license "AGPL-3.0-or-later"

  on_macos do
    if Hardware::CPU.arm?
      url "https://github.com/misty-org/misty/releases/download/misty-v#{version}/misty-agents-macos-aarch64"
    else
      url "https://github.com/misty-org/misty/releases/download/misty-v#{version}/misty-agents-macos-x86_64"
    end
  end

  on_linux do
    if Hardware::CPU.arm?
      url "https://github.com/misty-org/misty/releases/download/misty-v#{version}/misty-agents-linux-aarch64"
    else
      url "https://github.com/misty-org/misty/releases/download/misty-v#{version}/misty-agents-linux-x86_64"
    end
  end

  def install
    binary = Dir["misty-agents*"].find { |path| File.file?(path) } || "misty-agents"
    bin.install binary => "misty-agents"
    bin.install_symlink bin/"misty-agents" => "misty"
  end

  test do
    assert_match "misty-agents", shell_output("#{bin}/misty-agents --help 2>&1", 2)
  end
end
