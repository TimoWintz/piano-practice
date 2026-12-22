\version "2.24.0"

%% Piano Sonata No. 14 in C-sharp minor, Op. 27 No. 2 ("Moonlight"), 1st movement — L. van Beethoven.
%% Adapted from the Mutopia Project edition by Stewart Holmes (Mutopia-2007/02/11-276),
%% based on Berners (1908), licensed under Creative Commons Attribution-ShareAlike 2.5 (CC BY-SA 2.5).
%% Updated to LilyPond 2.24 with right-hand triplets kept on the upper staff for piano-practice.

\header {
  title = "Moonlight Sonata, op. 27 no. 2 (1st mvt)"
  composer = "Ludwig van Beethoven"
  copyright = "CC BY-SA 2.5"
}

upper = <<
  {
  \key cis \minor
  \time 2/2
  \clef "treble"
  
  s1*4 s2 r4 gis'8.^\pp gis'16 |
  gis'2. gis'8. gis'16 |
  


   


  gis'2 a'2-5 |
   


  gis'2 fis'4-4 


  b'4-5 |
  e'8-3 r8 r4 r2 |
  r2 r4 g'8. g'16 |
  g'2. g'8. g'16 |
  g'2. fis'4-4 |
   fis'2 


  g'4-5 


  e'4-4 |
  fis'2-5 fis'2 |
  b4 r4 r4  


  


  b'4 |
  
  c''2.-5 ais'4-4 |
  b'2.-5  


  b'4 |
  


  c''2.-5 ais'4-4 |
  b'2-5 b'2 |
  b'2  a'2 |
   g'2  fis'2 |
   cis'2 cis'4 cis'4 |
   fis4-1  r4 r4 cis''8. cis''16 |
  cis''2. cis''8. cis''16 |
  cis''2 bis'4 cis''4-4 |
  dis''2.-5  dis''4 |
  e''2-5  dis''4  cis''4 |
  s4\p 


  gis'4-4 


  a'4-5 


  fis'4-3 |
  s4 gis4 a4 fis4 |
  s4 cis''4-4 e''4 cis''4 |
   s4 cis'4-4 e'4 cis'4 |
   s1*2 |
  s1*3 |
  
  
  s4 \clef "bass"
  s4 \tuplet 3/2 { a8 dis4 } cis4 |
  bis,2 dis4 


   cis4 |
  bis,2 


   d4 


  cis4-2 |
  bis,2 s2 |
  s1 |
  
  s4 \clef "treble"
  s4 s4 gis'8.^\pp gis'16 |
  gis'2. gis'8. gis'16 |
  
   gis'2 


  a'2-5 |
   gis'2 


  fis'4-4 b'4-5 |
  e'8-3 r8 r4 r4 b'8. b'16 |
  b'2. b'8. b'16 |
   b'2 


  bis'4-5 cis''4-4 |
   dis''2 


  e''2-5 |
   d''2  bis'2 |
  cis''2.-5  cis''4 |
  


  d''2.-5 bis'4-4 |
  cis''2.-5 cis''4 |
  d''2. bis'4 |
  cis''2 cis''2 |
  b'!2. b'4 |
  a'4-4 a'4-5 gis'4-4 gis'4-5 |
  fis'2-4  gis'4 a'4-5 |
   gis'2\p gis'2-5 |
  cis'8-3 r8 s4 s2 |
  s1 |
  s1 |
  s2 \clef "bass"
  s4 


  bis4-5 |
  \clef "treble" s1 |
  s2 \clef "bass"
  s4 bis4-5 |
  s1 |
  s2 r2 |
  r2 < cis' gis e >2\pp |
  < cis' gis e >1^\fermata |
  
  \bar "|."
 
}
  \\
  {
  \clef "treble"
  \key cis \minor
  \time 2/2 


  \set fingeringOrientations = #'(up)
  
  \tuplet 3/2 { 
    gis8-1 cis'8-3 e'8-5 
    
    gis8 cis'8 e'8 gis8 cis'8 e'8 gis8 cis'8 e'8 |
    gis8 cis'8 e'8 gis8 cis'8 e'8 gis8 cis'8 e'8 gis8 cis'8 e'8 |
    


    a8-1 cis'8-2 e'8-4 a8 cis'8 e'8 a8 d'8-3 fis'8-5 a8 d'8 fis'8 |
    gis8 bis8-2 fis'8-5 gis8 cis'8-3 e'8-5 gis8 cis'8-4 dis'8-5 fis8 


    bis8-3 dis'8-5 |
     
    e8 gis8 


    cis'8-4  
    
    


    gis8-1 cis'8 e'8-4 gis8 cis'8 e'8-3 gis8 cis'8 e'8 |
    gis8 dis'8 fis'8 gis8 dis'8 fis'8 gis8 dis'8 fis'8 gis8 dis'8 fis'8 |
    gis8 cis'8 e'8 gis8 cis'8 e'8 a8 cis'8 fis'8 a8 cis'8 fis'8 |
    gis8 b8 e'8 gis8 b8 e'8 a8 b8 dis'8 a8-1 b8-1 


    dis'8-3 |
    gis8 b8 e'8-4 gis8 b8 e'8 gis8 b8 e'8 gis8 b8 e'8 |
    g8 b8 e'8 g8 b8 e'8 g8 b8 e'8-4 g8 b8 e'8-4 |
    g8 b8 f'8 g8 b8 f'8 g8 b8 f'8 g8 b8 f'8 |
    g8 c'8 e'8 g8 b8 e'8 g8 cis'8 e'8-3  
    fis8 cis'8 e'8 |
    fis8 b8 d'8 fis8 b8 d'8 g8 b8 cis'8 e8 b8 cis'8 |
    fis8 b8 


    d'8-4 fis8 b8 d'8 fis8 ais8 


    cis'8-3 fis8 ais8 cis'8 |
     
    b8-1 d'8 fis'8 b8 d'8 fis'8 b8 dis'8 fis'8 b8 dis'8 fis'8 |
    b8 e'8 g'8 b8 e'8 g'8 b8 e'8 g'8 b8 e'8 g'8 |
    b8 dis'8 fis'8 b8 dis'8 fis'8 b8 dis'8 fis'8 b8 dis'8 fis'8 |
    b8 e'8 g'8 b8 e'8 g'8 b8 e'8 g'8 b8 e'8 g'8 |
    b8 dis'8 fis'8 b8 dis'8 fis'8 b8 d'8 eis'8 b8 d'8 eis'8 |
    b8 cis'8 gis'8 b8 cis'8 gis'8 a8 cis'8 fis'8 a8 cis'8 fis'8 |
     
    g8 b8 


    d'8-3 g8 b8 d'8 fis8 a8 dis'8 fis8 a8 dis'8 |
    cis8 


    fis8-1 


    a8-4 


    cis8-1 


    fis8-2 


    a8-4 cis8 fis8 


    gis8-3 cis8 eis8 gis8 |
    
    fis8 a8-2 


    cis'8-4 
    


    a8-1 


    cis'8-2  
    fis'8-4 
    cis'8-1 fis'8 a'8-3 cis'8 fis'8 a'8 |
    cis'8 gis'8 b'8 cis'8 gis'8 b'8 cis'8 gis'8 b'8 cis'8 gis'8 b'8 |
    


    cis'8 fis'8 a'8-3 cis'8 fis'8 a'8 bis8 fis'8 a'8 cis'8 fis'8 a'8 |
    dis'8 fis'8 gis'8 dis'8 fis'8 gis'8 dis'8 fis'8 gis'8 dis'8-1 


    fis'8-2  


    gis'8 |
    e'8 gis'8 cis''8-4 e'8 gis'8 cis''8-3 


    dis'8 fis'8 a'8 cis'8 e'8 ais'8-4 |
    
    bis'8 bis8 dis'8 
    gis'8 bis8 dis'8 a'8 bis8 dis'8 fis'8 bis8 dis'8 |
    
    r8 bis8-4 dis'8-5 
    gis8-2 bis8-4 dis'8-5 a8-1 bis8 dis'8 fis8-2 bis8 dis'8 |
    
     e8  e'8-1 gis'8 
    cis''8 e'8 gis'8 e''8 e'8 gis'8 cis''8 e'8 gis'8 |
     
    r8 e8 gis8 
    cis'8 e8 gis8 e'8 e8 gis8 cis'8 e8 gis8 |
    
    \once \override PhrasingSlur.control-points = #'((1.17 . 5.8) (4.53 . 16.0) (21.1 . 19.0) (30.9 . 15.3))
    
    


    dis8-1 


    a8-3 


    fis8-2  bis8-5 a8-1 dis'8-4 bis8-1 fis'8-3 dis'8 a'8 fis'8 bis'8-5 |
     \once \override PhrasingSlur.control-points = #'((1.17 . 6.5) (4.53 . 18.0) (23.1 . 20.0) (28.5 . 12.0))
    
    


    e8-1 


    cis'8-4 


    gis8-2  
    e'8-5 cis'8-1 gis'8-2 e'8-1 


    cis''8-4 gis'8-2 e''8-5 cis''8-4 gis'8-2 |
    cis'8-1 fisis'8-3 e'8-2 ais'8-5 fisis'8-1 


    cis''8-3 ais'8-2 e''8-4 cis''8-2 fisis''8-5 e''8-1 ais''8-4 |
    fis'!8-1 


    bis'8-3 a'!8-2 dis''8-5 bis'8-1 fis''8-3 dis''8-2 a''8-4 fis''8-3 bis''8-5 a''8-1 dis'''8-4 |
    bis''8-2 fis''8-1 a''8-5 dis''8-2 fis''8-3 bis'8-1 dis''8-4 a'8-1 bis'8-5 fis'8-2 a'8-4 dis'8-1 |
    fis'8-4 bis8-1 dis'8-4 a8-1 bis8-5 fis8-2 
    a8_4 


    dis8-1 


    fis8-4 


    cis8-2 


    fis8-4 


    a8-5 |
    


    bis,8-1 fis8 gis8 a8 gis8 fis8 


    dis8-2 fis8 a8 cis8 fis8 a8 |
    


    bis,8-1 fis8 gis8 a8 gis8 fis8 d8 fis8 a8 cis8 fis8 a8 |
    


    bis,8-1 fis8 gis8 a8 gis8 fis8 
    


     cis8 


    e8-2 cis'8 cis8 e8 cis'8 |
    dis8 a8-4 cis'8 dis8 a8 cis'8 dis8 gis8-3 bis8 dis8 fis8-2 bis8 |
    e8 gis8-2 cis'8-4 gis8-2 cis'8-4 e'8-5 
    gis8-1 cis'8 e'8 gis8 cis'8 e'8 |
    gis8 dis'8 fis'8 gis8 dis'8 fis'8 gis8 dis'8 fis'8 gis8 dis'8 fis'8 |
    
    gis8 cis'8 e'8 gis8 cis'8 e'8-3 a8 cis'8 fis'8 a8 cis'8 fis'8 |
    gis8 b8 e'8 gis8 b8 e'8-3 a8 b8 dis'8 a8 b8 dis'8 |
    gis8 b8 e'8 b8 e'8 gis'8-4 b8 e'8 gis'8 b8 e'8 gis'8 |
    b8 fis'8 a'8 b8 fis'8 a'8 b8 fis'8 a'8 b8 fis'8 a'8 |
    


    b8 e'8 gis'8 b8 e'8 gis'8-3 bis8 fis'8 gis'8 cis'8-1 e'8-1 gis'8-2 |
    dis'8 fis'8 gis'8-3 dis'8 fis'8 gis'8 e'8 gis'8 cis''8-4 e'8 gis'8 cis''8-3 |
    d'8 fis'8 a'8 d'8 fis'8 a'8 bis8 fis'8 gis'8 bis8 fis'8 gis'8 |
    cis'8 e'8 gis'8 cis'8 e'8 gis'8 cis'8 eis'8 gis'8 cis'8 eis'8 gis'8 |
    cis'8 fis'8 a'8 cis'8 fis'8 a'8 cis'8 fis'8 a'8 cis'8 fis'8 a'8 |
    cis'8 eis'8 gis'8 cis'8 eis'8 gis'8 cis'8 eis'8 gis'8 cis'8 eis'8 gis'8 |
    cis'8 fis'8 a'8 cis'8 fis'8 a'8 cis'8 fis'8 a'8 cis'8 fis'8 a'8 |
    cis'8 eis'8 gis'8 cis'8 eis'8 gis'8 cis'8 fis'8 a'8 cis'8 fis'8 a'8 |
    b!8 fis'8 a'8 b8 fis'8 a'8 b8 fis'8 a'8 b8 e'!8 gis'8 |
    a8 e'8 gis'8 a8 dis'8 fis'8-3 gis8 dis'8 fis'8 gis8 cis'8 e'8-3 |
     
    fis8 cis'8 dis'8 fis8 cis'8 dis'8 gis8 cis'8 dis'8 a8 cis'8 


     dis'8 |
    


    gis8-1 


    cis'8-2 


    e'8-3 gis8 cis'8 


    e'8-4 fis8 bis8 


    dis'8-3 fis8 bis8 


    dis'8-4 |
    


    e8-1 gis8 


    cis'8-4  
    gis8-2 cis'8-4 e'8-5 gis8 cis'8 e'8 gis8 cis'8 e'8 |
    gis8-2 dis'8-4 fis'8-5 gis8 dis'8 fis'8 gis8 dis'8 fis'8 gis8 dis'8 fis'8 |
    gis8-1 e'8-4 cis'8-2 gis'8-5 e'8-1 cis''8-4 gis'8-1 e''8-4 cis''8-2 gis''8-5 e''8 cis''8 |
    bis'8-1 dis''8-3 a'8-1 bis'8-5 fis'8-2 a'8-4 dis'8-1 fis'8-3 


    a8-1 ~ a8 gis8-3 fis8-2 |
    < cis'

 -4 e

 _1 >8 e'8-5 cis'8-1 gis'8-3 e'8-2 


    cis''8-5 gis'8-1 e''8-4 cis''8-2 gis''8-5 e''8-4 cis''8-2 |
    bis'8-1 dis''8-3 a'8-1 bis'8-5 fis'8-3 a'8-4 dis'8-2 fis'8-3 


    a8-1 ~ a8 gis8-3 fis8-2 |
    


    < cis'-4 e-1 >8 gis8 cis'8 e'8 cis'8 gis8 r8 e8 gis8 cis'8 gis8 e8 |
    r8 cis8 e8 gis8 e8 cis8 } }
>>

lower = {
  
  \key cis \minor
  \time 2/2
  \clef "bass"
  
  


  < cis cis, >1 |
  < b, b,, >1 |
  < a, a,, >2 < fis, fis,,-5 >2 |
  < gis, gis,,-4 >2 < gis, gis,,-5 >2 |
  < cis gis, cis, >1 |
  < bis, gis, bis,, >1 |
  < cis cis, >2 < fis, fis,,-5 >2 |
  < b, b,,-4 >2 < b, b,,-5 >2 |
  < e e,-3 >1 |
  < e e,-4 >1 |
  < d d, >1 |
  < c c, >4 < b, b,,-5 >4 < ais, ais,,-4 >2 |
  
  < b, b,, >2 e,4-3 g,4-2 |
  fis,2-3 < fis, fis,,

 -5 >2 |
  
  < b, b,, >1 ~ |
  < b, b,, >4 < e e, >4 < g g,-4 >4 < e e, >4 |
  < b, b,,-5 >1 ~ |
  < b, b,, >4 < e e, >4 < g g, >4 < e e, >4 |
  < b, b,, >2 < gis, gis,, >2 |
  < eis, eis,,-5 >2 < fis, fis,, >2 |
  
  < b, b,, >2 < bis, bis,, >2 |
  cis,2-1 cis,2-2 |
  
  < fis, cis, fis,, >1 |
  < eis cis eis, >1 |
  < fis fis,-4 >2 < dis dis, >4 < cis cis, >4 |
  < bis, gis, bis,, >2. < bis, gis, bis,, >4 |
  < cis gis, cis,-4 >2 < fis, fis,, >4 < fisis, fisis,, >4 |
  < gis, gis,,

 -4 >1 |
  < gis, gis,,

 -5 >1 |
  < gis, gis,, >1 |
  < gis, gis,, >1 |
  < gis, gis,, >1 |
  < gis, gis,, >1 |
  < gis, gis,, >1 |
  < gis, gis,, >1 ~ |
  < gis, gis,, >1 ~ |
  < gis, gis,, >1 |
  < gis, gis,, >1 |
  < gis, gis,, >1 |
  < gis, gis,, >2 < a, a,,-4 >2 |
  < fis, fis,, >2 < gis, gis,, >2 |
  < cis gis, cis, >1 |
  < bis, gis, bis,, >1 |
  < cis cis, >2 < fis, fis,,-5 >2 |
  < b, b,,-3 >2 < b, b,,-5 >2 |
  < e e, >1 |
  < dis dis,-4 >1 |
  < e e,-5 >2 < dis dis,-4 >4 < cis cis, >4 |
  < bis, gis, bis,,-5 >2 < cis gis, cis, >2 |
  < fis, fis,,-5 >2 < gis, gis,, >2 |
  < cis cis, >1 ~ |
  < cis cis, >4 < fis fis, >4 < a a,-4 >4 < fis fis, >4 |
  < cis cis,

 -5 >1 ~ |
  < cis cis, >4 < fis fis, >4 < a a,-4 >4 < fis fis, >4 |
  < cis cis, >2 < fis, fis,,-5 >2 |
  < dis dis, >2. < e e,-3 >4 |
  < cis cis,-5 >4 < dis dis,-4 >4 < bis, bis,,-5 >4 < cis cis, >4 |
  
  < a, a,, >2 < gis, gis,, >4 < fis, fis,, >4 |
  < gis, gis,, >2 < gis, gis,, >2 |
  
  << {
       gis,2. gis,8.-1 gis,16-2 |
       gis,2.-1 gis,8. gis,16 |
       gis,2. gis,8. gis,16 |
       gis,2. gis,8. gis,16 |
       gis,2. gis,8. gis,16 |
       gis,2. gis,8. gis,16 |
        gis,2 cis2-1 |
       gis,2 \tuplet 3/2 { gis,8 cis8 gis,8 } \tuplet 3/2 { e,8_4 gis,8 e,8 }
     } \\ {
       cis,1 |
       bis,,1-5 |
       cis,1-3 |
       gis,,1-5 |
       cis,1-4 |
       gis,,1-5 |
        cis,1 ~ |
       cis,1 |
      
     } >> cis,2\pp < cis gis, cis, >2_\markup \line { \column { \italic "attacca subito" \italic "il seguente"}} |
  < cis gis, cis, >1^\fermata |
  
  \bar "|."
 
}

\score {
  \new PianoStaff <<
    \new Staff = "upper" \upper
    \new Staff = "lower" \lower
  >>
  \layout { }
  \midi { \tempo 4 = 54 }
}
