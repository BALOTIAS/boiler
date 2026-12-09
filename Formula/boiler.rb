class Boiler < Formula
  desc "Preheated single-file Rust runtime, direct SQL over files, and MCP server"
  homepage "https://boiler.sh"
  version "0.1.1"
  license "MIT"

  on_macos do
    if Hardware::CPU.arm?
      url "https://github.com/BALOTIAS/boiler/releases/download/v0.1.1/boiler-aarch64-apple-darwin.tar.gz"
    else
      url "https://github.com/BALOTIAS/boiler/releases/download/v0.1.1/boiler-x86_64-apple-darwin.tar.gz"
    end
  end

  on_linux do
    if Hardware::CPU.arm?
      url "https://github.com/BALOTIAS/boiler/releases/download/v0.1.1/boiler-aarch64-unknown-linux-musl.tar.gz"
    else
      url "https://github.com/BALOTIAS/boiler/releases/download/v0.1.1/boiler-x86_64-unknown-linux-musl.tar.gz"
    end
  end

  def install
    bin.install "boiler"
    bin.install_symlink "boiler" => "boil"
    bin.install_symlink "boiler" => "bl"
  end

  test do
    assert_match "boiler 0.1.1", shell_output("#{bin}/boiler --version")
    assert_match "boiler 0.1.1", shell_output("#{bin}/boil --version")
    assert_match "boiler 0.1.1", shell_output("#{bin}/bl --version")
  end
end
