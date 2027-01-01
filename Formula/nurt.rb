# Copyright (c) 2026 Dariusz Naharnowicz | Danaco. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# https://github.com/DanacoOfficial | support@danaco-group.pl
#
# Module:           packaging/homebrew/nurt.rb.in
# Responsibility:   Template of the Homebrew formula of Danaco Nurt in the tap.
# Dependencies:     none
# Author:           Danaco Official
# Version:          0.1.17, 2026-12-04
# License:          see the LICENSE file or https://www.danaco-group.pl

class Nurt < Formula
  desc "Command shell and language where every change can be undone"
  homepage "https://nurt.danaco-group.pl"
  version "0.1.17"
  license :cannot_represent

  depends_on "dotnet"

  on_macos do
    on_arm do
      url "https://github.com/DanacoOfficial/danaco-nurt/releases/download/v0.1.17/nurt-0.1.17-aarch64-apple-darwin.tar.gz"
      sha256 "cd1e8ebb216877c4d57c453294a41f6384ec5224c3fd70b68741a65e16f84a37"
    end
    on_intel do
      url "https://github.com/DanacoOfficial/danaco-nurt/releases/download/v0.1.17/nurt-0.1.17-x86_64-apple-darwin.tar.gz"
      sha256 "c96d662993a040f36ba4f2cd6b879431901a3a269b068054e358a522b40d8223"
    end
  end

  on_linux do
    on_arm do
      url "https://github.com/DanacoOfficial/danaco-nurt/releases/download/v0.1.17/nurt-0.1.17-aarch64-unknown-linux-gnu.tar.gz"
      sha256 "e6ce330df273965e72e7d0f402ae59f1768d7d38dc92e622f5abca0ec57f94b9"
    end
    on_intel do
      url "https://github.com/DanacoOfficial/danaco-nurt/releases/download/v0.1.17/nurt-0.1.17-x86_64-unknown-linux-gnu.tar.gz"
      sha256 "2c1ed78bea4d5c5a952f54669147bc1364f91877687a69ecbdc3486abfcf701c"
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

# Copyright (c) 2026 Dariusz Naharnowicz | Danaco. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# Support: support@danaco-group.pl
