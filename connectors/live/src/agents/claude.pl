# SPDX-License-Identifier: GPL-3.0-or-later
# Tells what is new in the Claude Code sessions of the last week. It only reads.
#
# After __END__ come the sessions Inbox knows and how far it read each one: "id bytes".
#   !  what `claude agents --json` says about the open sessions
#   %  a mark that changes when any Codex session does
#   #  a session, and how far it was read now. Its new lines follow.
use strict;
use warnings;
use File::Glob 'bsd_glob';

my %from;
while (my $line = <DATA>) {
    $from{$1} = $2 if $line =~ /^(\S+) (\d+)$/;
}
my $home = $ENV{HOME};
$home =~ s/([\\\[\]{}*?~ ])/\\$1/g;
my $week = time - 7 * 86400;
binmode STDOUT;

my $open = `claude agents --json 2>/dev/null </dev/null` // '';
$open =~ s/\s*\n\s*/ /g;
print "!$open\n";

my ($count, $size, $newest) = (0, 0, 0);
for my $path (bsd_glob("$home/.codex/sessions/*/*/*/*.jsonl")) {
    my @s = stat $path or next;
    next if $s[9] < $week;
    ($count, $size) = ($count + 1, $size + $s[7]);
    $newest = $s[9] if $s[9] > $newest;
}
print '%', ($count ? "$count-$size-$newest" : ''), "\n";

my @sessions;
for my $path (bsd_glob("$home/.claude/projects/*/*.jsonl")) {
    my ($id) = $path =~ m{/([0-9A-Za-z-]{1,64})\.jsonl$} or next;
    my @s = stat $path or next;
    push @sessions, [$id, $path, $s[7], $s[9]] if $s[9] >= $week;
}
# What does not fit now is read the next time, newest first.
my $left = 24_000_000;
for (sort { $b->[3] <=> $a->[3] } @sessions) {
    my ($id, $path, $end) = @$_;
    my $at = $from{$id} // 0;
    $at = 0 if $at > $end;
    my @new;
    if ($end > $at && $left > 0 && open my $file, '<', $path) {
        binmode $file;
        seek $file, $at, 0;
        while (my $line = <$file>) {
            last if $line !~ /\n\z/;    # still being written
            $at += length $line;
            # Inside a text the quotes are escaped, so these only match the structure.
            next if $line !~ /^\{.*?"type":"(?:user|assistant|custom-title|ai-title)"/;
            next if $line =~ /"type":"(?:tool_result|tool_use|thinking)"/;
            $left -= length $line;
            push @new, $line;
        }
    }
    print "#$id $at\n", @new;
}
__END__
