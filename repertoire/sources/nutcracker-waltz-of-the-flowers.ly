\version "2.24.0"

%% Main horn waltz melody and sparkling clarinet answer in D major with sweeping 3/4 waltz bass.
%% An arrangement for piano-practice, level 3. The melody is in the
%% public domain; this arrangement is dedicated to the public domain under
%% CC0 1.0 (https://creativecommons.org/publicdomain/zero/1.0/).

\header {
  title = "Waltz of the Flowers, from The Nutcracker"
  composer = "Pyotr Ilyich Tchaikovsky"
  arranger = "piano-practice"
  copyright = "CC0 1.0"
}

upper = {
  \clef treble
  \key d \major
  \time 3/4
  % Horn melody (A)
  a'4-1 d''-2 fis''-4 | g''2-5 fis''4-4 | fis''2.-4~ | fis''2 r4 |
  a'4-1 d''-2 fis''-4 | g''2-5 fis''8-4 e''-3 | a''2-5 d''4-2 | a'2.-1 |
  % Clarinet answer (B)
  a'8-1 b'-2 cis''-3 d''-4 e''4-5 | dis''8-3 fis''-5 dis''-3 fis''-5 e''4-4 |
  c''8-1 d''-2 dis''-3 e''-4 fis''4-5 | e''8-4 d''-3 cis''-2 d''-3 b'4-1 |
  g'8-1 a'-2 b'-3 cis''-4 d''4-5 | fis'8-1 g'-2 a'-3 b'-4 cis''4-5 |
  e''8-5 ees''-4 d''-3 cis''-2 b'-1 bes'-2 | a'2.-1 |
  % Horn melody returns (A')
  <a' d''>4-2 <d'' fis''>-4 <fis'' a''>-5 | <e'' g''>2-4 <d'' fis''>4-3 | <d'' fis''>2.-3~ | <d'' fis''>2 r4 |
  <a' d''>4-2 <d'' fis''>-4 <fis'' a''>-5 | <e'' g''>2-4 fis''8-3 e''-2 | <d'' a''>2-5 <a' d''>4-2 | <fis' a'>2.-1 |
  % Closing dance phrase (C)
  b'4-1 d''-2 g''-5 | fis''2-4 d''4-2 | e''4-3 g''-5 cis''-2 | d''2-3 a'4-1 |
  b'4-1 d''-2 g''-5 | fis''4-4 d''-2 b'-1 | <g' cis'' e''>2-4 <g' cis''>4-2 | <fis' a' d''>2.-3 |
  \bar "|."
}

lower = {
  \clef bass
  \key d \major
  \time 3/4
  d,4-5 <fis a> <fis a> | d,4-5 <g bes> <g bes> | d,4-5 <fis a> <fis a> | d,4-5 <fis a> <fis a> |
  d,4-5 <fis a> <fis a> | d,4-5 <g bes> <g bes> | d,4-5 <fis a> <fis a> | d,4-5 <fis a> <fis a> |
  d4-2 <fis a> <fis a> | cis4-3 <g a> <g a> | c4-3 <fis a> <fis a> | b,4-4 <g b> <g b> |
  g,4-5 <g b> <g b> | a,4-5 <e g a> <e g a> | b,4-4 <g b> <g bes> | a,4-5 <e g a> <e g a> |
  d,4-5 <fis a> <fis a> | d,4-5 <g bes> <g bes> | d,4-5 <fis a> <fis a> | d,4-5 <fis a> <fis a> |
  d,4-5 <fis a> <fis a> | d,4-5 <g bes> <g bes> | d,4-5 <fis a> <fis a> | d,4-5 <fis a> <fis a> |
  g,4-5 <g b> <g b> | d,4-5 <fis a> <fis a> | a,4-5 <e g a> <e g a> | d,4-5 <fis a> <fis a> |
  g,4-5 <g b> <g b> | d,4-5 <fis a> <fis a> | a,4-5 <e g a> <e g a> | <d, a, d>2. |
  \bar "|."
}

\score {
  \new PianoStaff <<
    \new Staff = "upper" \upper
    \new Staff = "lower" \lower
  >>
  \layout { }
  \midi { \tempo 4 = 138 }
}
