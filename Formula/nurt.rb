# Copyright (c) 2026 Dariusz Naharnowicz @Danaco Group. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# https://github.com/DanacoOfficial | support@danaco-group.pl
#
# Module:           packaging/homebrew/nurt.rb.in
# Responsibility:   Template of the Homebrew formula of Danaco Nurt in the tap.
# Dependencies:     none
# Author:           Danaco Official
# Version:          0.1.18, 2026-12-04
# License:          see the LICENSE file or https://www.danaco-group.pl

class Nurt < Formula
  desc "Command shell and language where every change can be undone"
  homepage "https://nurt.danaco-group.pl"
  version "0.1.18"
  license :cannot_represent

  depends_on "dotnet"

  on_macos do
    on_arm do
      url "https://github.com/DanacoOfficial/danaco-nurt/releases/download/v0.1.18/nurt-0.1.18-aarch64-apple-darwin.tar.gz"
      sha256 "09a8b0f06b42744ee2ee501be7cfeaf560eaeebc67643c0107eecd7b0c010bbe"
    end
    on_intel do
      url "https://github.com/DanacoOfficial/danaco-nurt/releases/download/v0.1.18/nurt-0.1.18-x86_64-apple-darwin.tar.gz"
      sha256 "bf2b633dcde489e649cd84de804b0cf583e4f92196de1a64fba4170e71800bac"
    end
  end

  on_linux do
    on_arm do
      url "https://github.com/DanacoOfficial/danaco-nurt/releases/download/v0.1.18/nurt-0.1.18-aarch64-unknown-linux-gnu.tar.gz"
      sha256 "923561e8786516ece8943ac36869f724c2656fb35dd0c2942a7bf23114582555"
    end
    on_intel do
      url "https://github.com/DanacoOfficial/danaco-nurt/releases/download/v0.1.18/nurt-0.1.18-x86_64-unknown-linux-gnu.tar.gz"
      sha256 "31f144280bbfc867b463027aec8376b44e23b2e8cd96cca9dd53f7899866730c"
    end
  end

  def install
    bin.install "nurt"
    # The names of the compatibility interpreters stay in a private directory,
    # so that the formulae node, powershell and bash do not conflict with this
    # one; the caveats name the directory to put at the end of PATH.
    (libexec/"compat").mkpath
    %w[sh bash pwsh powershell node npm npx].each do |name|
      (libexec/"compat").install_symlink bin/"nurt" => name
    end
    odie "the archive lacks the OpenSSL component" unless (buildpath/"openssl").directory?
    (lib/"nurt/openssl").install Dir["openssl/*"]
    man1.install Dir["man/man1/*"] if (buildpath/"man/man1").directory?
    bash_completion.install "completions/nurt.bash" => "nurt" if (buildpath/"completions/nurt.bash").exist?
    zsh_completion.install "completions/_nurt" if (buildpath/"completions/_nurt").exist?
    fish_completion.install "completions/nurt.fish" if (buildpath/"completions/nurt.fish").exist?
  end

  def caveats
    <<~EOS
      nurt runs as sh, bash, pwsh, powershell, node, npm and npx under the names in
        #{opt_libexec}/compat
      Add that directory at the end of PATH to use them; programs of the same
      name that are found earlier keep precedence, and after they are removed
      the names reach nurt:
        export PATH="$PATH:#{opt_libexec}/compat"
      Removing the formula removes the names.
    EOS
  end

  test do
    assert_match(/\Anurt \d/, shell_output("#{bin}/nurt version"))
    %w[sh bash pwsh powershell node npm npx].each do |name|
      assert_equal bin/"nurt", (libexec/"compat"/name).readlink
    end
  end
end

# Copyright (c) 2026 Dariusz Naharnowicz @Danaco Group. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# Support: support@danaco-group.pl
