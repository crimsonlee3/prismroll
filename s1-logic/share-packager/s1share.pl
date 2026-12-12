#!/usr/bin/perl
# S1 Share Packager - make a Studio One song shareable (Traven Audio, 2026-12-12).
#
# A Studio One .song (5.x, 6.x) is a zip. It stores ABSOLUTE paths to every file it uses: audio clips
# (Song/mediapool.xml) and the samples inside instruments such as Impact XT / Sample One (preset files in the zip,
# often binary / UTF-16). When the song is sent alone, those files stay on the sender's drive -> "missing files".
#
# This tool, without changing the original:
#   1. opens a copy of the .song, finds every file path inside it (text and binary entries),
#   2. copies each file that exists on this Mac into  "<Song> - Shareable/Media/",
#   3. points the song's text entries at the copies (so Studio One finds them inside the song folder),
#   4. copies the song folder's own Media folder too, writes "Packager Report.txt", and
#   5. zips the whole folder into "<Song> - Shareable.zip" (next to the original song).
# Uses only what macOS ships with: perl, unzip, zip, ditto, osascript.
use strict;
use warnings;
use File::Basename qw(basename dirname);
use File::Copy qw(copy);
use File::Path qw(make_path remove_tree);
use File::Find qw(find);
use File::Temp qw(tempdir);
use Cwd qw(abs_path);

my @EXT = qw(wav wave aif aiff aifc mp3 m4a aac flac ogg caf rx2 rex rcy sfz sf2 mid midi wv opus);
my $EXT = join "|", @EXT;

sub osa {
    my ($script) = @_;
    open(my $fh, "-|", "/usr/bin/osascript", "-e", $script) or return "";
    local $/; my $out = <$fh> // ""; close $fh; chomp $out; return $out;
}
sub alert {
    my ($msg) = @_; $msg =~ s/\\/\\\\/g; $msg =~ s/"/\\"/g;
    osa(qq{display dialog "$msg" buttons {"OK"} default button "OK" with title "S1 Share Packager"});
}
sub urldecode { my $s = shift; $s =~ s/%([0-9A-Fa-f]{2})/chr(hex($1))/ge; return $s; }
sub urlencode_path {  # Studio One writes file:/// URLs with %20 etc.
    my $s = shift; $s =~ s/([^A-Za-z0-9\/\-\._~])/sprintf("%%%02X", ord($1))/ge; return $s;
}
sub xml_unescape { my $s = shift; $s =~ s/&amp;/&/g; $s =~ s/&apos;/'/g; $s =~ s/&quot;/"/g; $s =~ s/&lt;/</g; $s =~ s/&gt;/>/g; return $s; }

# ---------------------------------------------------------------- pick the song
my $song = $ARGV[0];
unless ($song) {
    $song = osa('POSIX path of (choose file with prompt "Choose the Studio One song (.song) to make shareable:")');
}
exit 0 unless $song;
$song = abs_path($song);
unless (-f $song && $song =~ /\.song$/i) { alert("Please choose a Studio One .song file."); exit 1; }
my $song_dir  = dirname($song);
(my $song_name = basename($song)) =~ s/\.song$//i;
my $out_dir   = "$song_dir/$song_name - Shareable";
my $media_out = "$out_dir/Media";
if (-e $out_dir) {
    my $r = osa(qq{button returned of (display dialog "\\"$song_name - Shareable\\" already exists next to the song. Replace it?" buttons {"Cancel", "Replace"} default button "Replace" with title "S1 Share Packager")});
    exit 0 unless $r eq "Replace";
    remove_tree($out_dir);
}
make_path($media_out);

# ---------------------------------------------------------------- unpack a copy
my $tmp = tempdir(CLEANUP => 1);
system("/usr/bin/unzip", "-qq", "-o", $song, "-d", "$tmp/song") == 0
    or do { alert("Could not open the song (it is not a valid .song zip)."); exit 1; };
my @entries;
find({ wanted => sub { push @entries, $File::Find::name if -f $_ }, no_chdir => 1 }, "$tmp/song");

# ---------------------------------------------------------------- find every file the song points to
my (%refs, %raw_of);   # path -> 1 ; path -> [raw strings as written in the song]
for my $e (@entries) {
    open(my $fh, "<:raw", $e) or next; local $/; my $data = <$fh>; close $fh;
    my $text = $data; $text =~ s/\x00//g;                         # UTF-16 strings -> plain
    while ($text =~ m{(file://[^"<>\x00-\x1f]*?\.(?:$EXT))(?![A-Za-z0-9])}gio) {
        my $raw = $1; my $p = urldecode(xml_unescape($raw)); $p =~ s{^file://(localhost)?}{};
        $p =~ s{^/([A-Za-z]:/)}{$1};                               # Windows drive letter
        $refs{$p} = 1; push @{ $raw_of{$p} }, $raw;
    }
    while ($text =~ m{((?:/Users|/Volumes|/Library|/Applications)/[^"<>\x00-\x1f]*?\.(?:$EXT))(?![A-Za-z0-9])}gio) {
        my $raw = $1; my $p = xml_unescape($raw); $refs{$p} = 1; push @{ $raw_of{$p} }, $raw;
    }
}

# ---------------------------------------------------------------- copy what exists
my (%new_of, %taken, @copied, @missing, @windows);
for my $p (sort keys %refs) {
    if ($p =~ m{^[A-Za-z]:/}) { push @windows, $p; next; }
    my $src = $p;
    unless (-f $src) {
        # moved since? look in the song folder's Media by file name
        my $alt = "$song_dir/Media/" . basename($p);
        if (-f $alt) { $src = $alt; } else { push @missing, $p; next; }
    }
    my $name = basename($src); my $dst = "$media_out/$name"; my $n = 2;
    while ($taken{lc $dst}) {                                     # same name from two folders
        my $sub = "$media_out/Same name $n"; make_path($sub); $dst = "$sub/$name"; $n++;
    }
    $taken{lc $dst} = 1;
    if (copy($src, $dst)) { push @copied, $src; $new_of{$p} = $dst; } else { push @missing, "$p (could not copy: $!)"; }
}
# the song folder's own Media folder (recordings etc.) - keep it all
if (-d "$song_dir/Media") {
    find({ no_chdir => 1, wanted => sub {
        return unless -f $_; my $name = basename($_); my $dst = "$media_out/$name";
        return if $taken{lc $dst}; $taken{lc $dst} = 1; copy($_, $dst);
    } }, "$song_dir/Media");
}

# ---------------------------------------------------------------- point the song's text entries at the copies
my $edited = 0;
for my $e (@entries) {
    next unless $e =~ /\.(xml|songx|txt|preset|instrument|multipreset)$/i || -T $e;
    open(my $fh, "<:raw", $e) or next; local $/; my $data = <$fh>; close $fh;
    next if $data =~ /\x00/;                                      # binary / UTF-16: leave it (search fixes it)
    my $orig = $data;
    for my $p (keys %new_of) {
        my $new_url = "file://" . urlencode_path($new_of{$p});
        for my $raw (@{ $raw_of{$p} }) {
            my $rep = $raw =~ /^file:/i ? $new_url : $new_of{$p};
            (my $rx = $raw) =~ s/&/&amp;/g;                        # as written inside XML attributes
            $data =~ s/\Q$raw\E/$rep/g; $data =~ s/\Q$rx\E/$rep/g;
        }
    }
    if ($data ne $orig) { open(my $o, ">:raw", $e) or next; print $o $data; close $o; $edited++; }
}
my $new_song = "$out_dir/$song_name.song";
{
    my $cwd = Cwd::getcwd(); chdir "$tmp/song";
    system("/usr/bin/zip", "-qrX", $new_song, ".") == 0 or do { chdir $cwd; alert("Could not write the new song."); exit 1; };
    chdir $cwd;
}
copy($song, "$out_dir/$song_name (original, untouched).song.bak");

# ---------------------------------------------------------------- report + zip
my $r = "S1 Share Packager report - $song_name\n" . ("=" x 60) . "\n\n";
$r .= sprintf("Files the song uses: %d\nCopied into Media/: %d\nSong entries updated to the copies: %d\n\n",
              scalar(keys %refs), scalar(@copied), $edited);
$r .= "HOW TO OPEN (the person receiving it):\n"
    . "  1. Unzip \"$song_name - Shareable.zip\" anywhere and open \"$song_name.song\" from that folder.\n"
    . "  2. If Studio One still lists missing files, click \"Search\" in that window and choose the\n"
    . "     \"Media\" folder inside the Shareable folder - every collected file is in there.\n"
    . "  3. Third-party instruments (Kontakt, Serum, Battery...) must be installed on both Macs;\n"
    . "     their own sample libraries are not inside the song.\n\n";
$r .= "MISSING on this Mac (not collected - find these and run the packager again):\n" . (join("", map {"  - $_\n"} @missing) || "  none\n") . "\n";
$r .= "Saved on a Windows PC path (not on this Mac):\n" . (join("", map {"  - $_\n"} @windows) || "  none\n") . "\n";
$r .= "Collected:\n" . join("", map {"  - $_\n"} @copied);
open(my $rf, ">", "$out_dir/Packager Report.txt"); print $rf $r; close $rf;

my $zip = "$song_dir/$song_name - Shareable.zip"; unlink $zip;
system("/usr/bin/ditto", "-c", "-k", "--sequesterRsrc", "--keepParent", $out_dir, $zip);
my $bad = @missing + @windows;
alert(sprintf("Done.\n\n%d files collected%s.\n\nSend this file:\n%s\n\n(The report inside lists everything.)",
              scalar(@copied), $bad ? ", $bad still MISSING (see the report)" : ", nothing missing", "$song_name - Shareable.zip"));
system("/usr/bin/open", "-R", $zip);
