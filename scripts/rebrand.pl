#!/usr/bin/perl
# Rebrand Limusic -> Topify in-place. Usage: perl rebrand.pl <file>...
# External services owned by the original project (domains, Weblate, Android repo)
# are protected so they keep pointing at what actually exists.
use strict;
use warnings;

my $APP_CODE = qr{^(ui|src-tauri|crates|website)/};

for my $file (@ARGV) {
    open(my $in, '<:raw', $file) or die "read $file: $!";
    local $/;
    my $s = <$in>;
    close $in;
    my $orig = $s;
    my @keep;
    my $protect = sub { push @keep, $_[0]; "\x00KEEP" . $#keep . "\x00" };

    # 1. domains of the original project's infrastructure
    $s =~ s{((?:sync|lyrics)\.limusic\.app)}{$protect->($1)}ge;
    $s =~ s{(://limusic\.app)}{$protect->($1)}ge;
    $s =~ s{(limusic\.app)}{$protect->($1)}ge if $file =~ $APP_CODE;
    # 2. third-party projects that keep their names
    $s =~ s{(weblate\.org/[\w/-]*limusic)}{$protect->($1)}ge;
    $s =~ s{(limusic update tes[tT])}{$protect->($1)}ge;
    $s =~ s{(SimoHypers/limusic-android)}{$protect->($1)}ge;
    # 3. our repo and identifiers
    $s =~ s{SimoHypers/limusic}{kreskon/Topify}g;
    $s =~ s{com\.limusic\.desktop}{com.kreskon.topify}g;
    # 4. the name itself
    $s =~ s{LIMUSIC}{TOPIFY}g;
    $s =~ s{Limusic}{Topify}g;
    $s =~ s{limusic}{topify}g;
    # 5. restore protected spans
    $s =~ s{\x00KEEP(\d+)\x00}{$keep[$1]}g;

    next if $s eq $orig;
    open(my $out, '>:raw', $file) or die "write $file: $!";
    print $out $s;
    close $out;
}
