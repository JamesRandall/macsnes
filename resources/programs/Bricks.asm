; Bricks: a small game. Left and right move, Y or B lets the ball go, and
; START begins. Until then, it plays by itself.
;
; The best score's kept in the cartridge, so it's there next time.

        title "BRICKS"
        sram 2
        include "lib/start.inc"
        include "lib/sound.inc"

ACROSS = 14                     ; bricks, 16 dots wide
DOWN = 8                        ; rows of them, 8 tall
FIRST = 40                      ; the line they start on
BATLINE = 208

BallX = $20                     ; dots, and 256ths of them
BallY = $22
GoX = $24                       ; how far it goes in a frame
GoY = $26
BatX = $28
Left = $2A                      ; bricks that are left
Lives = $2B
Playing = $2C                   ; whether somebody is
Held = $2D                      ; the ball's still on the bat
Score = $2E                     ; four digits, as they look in hex
Best = $30
Level = $32
Hit = $34                       ; a brick to take off the picture: where, or 0
Temp = $36
Row = $38
Fast = $3A

Wall = $0600                    ; a byte for every brick: its colour, or 0
Saved = $700000                 ; in the cartridge: "BRIK", and the score

Main:   lda #$09
        sta BGMODE
        lda #$60                ; maps: bricks $6000, the back $6400, words $6800
        sta BG1SC
        lda #$64
        sta BG2SC
        lda #$68
        sta BG3SC
        lda #$11
        sta BG12NBA
        lda #$02
        sta OBSEL
        ldx #0
        stx VMADDL
        ldx #Font
        ldy #FontEnd-Font
        jsr Copy
        ldx #$1000
        stx VMADDL
        ldx #Blocks
        ldy #BlocksEnd-Blocks
        jsr Copy
        ldx #$4000
        stx VMADDL
        ldx #Things
        ldy #ThingsEnd-Things
        jsr Copy
        lda #0
        ldx #Palette
        ldy #PaletteEnd-Palette
        jsr Colours
        lda #128
        ldx #ThingColours
        ldy #32
        jsr Colours

        ldx #$6400              ; the back
        stx VMADDL
        ldx #$0005
        ldy #$400
.back:  stx VMDATAL
        dey
        bne .back
        ldx #$6000+3*32         ; the top, and the sides
        stx VMADDL
        ldx #0
.top:   lda #4
        cpx #1
        beq .corner
        cpx #30
        beq .corner
        cpx #0
        beq .none
        cpx #31
        bne .put
.none:  lda #0
        bra .put
.corner: lda #6
.put:   sta VMDATAL
        stz VMDATAH
        inx
        cpx #32
        bne .top
        lda #$81                ; downwards, this time
        sta VMAIN
        ldx #$6000+4*32+1
        jsr Side
        ldx #$6000+4*32+30
        jsr Side
        lda #$80
        sta VMAIN

        lda #$20
        sta Style
        ldx #$6800+1*32+2
        stx VMADDL
        ldx #Words
        jsr Print
        lda #$24
        sta Style
        ldx #$6800+18*32+8
        stx VMADDL
        ldx #Begins
        jsr Print

        ; What was the best?
        rep #$20
        lda.l Saved
        cmp #'B'|('R'<<8)
        bne .new
        lda.l Saved+2
        cmp #'I'|('K'<<8)
        bne .new
        lda.l Saved+4
        bra .was
.new:   lda #'B'|('R'<<8)
        sta.l Saved
        lda #'I'|('K'<<8)
        sta.l Saved+2
        lda #$0100
        sta.l Saved+4
.was:   sta Best
        sep #$20
        lda #$17
        sta TM
        stz Playing
        jsr NewGame
        jsr Begin

.loop:  jsr Buttons
        jsr Ball
        jsr Show
        jsr Wait
        bra .loop

Side:   stx VMADDL
        ldy #24
        ldx #3
.down:  stx VMDATAL
        dey
        bne .down
        rts

; Everything back to how it starts.
NewGame: ldx #0
        stx Score
        stx Level
        lda #3
        sta Lives
        ldx #$0180
        stx Fast
; A new wall. (The picture's off while it's built.)
NewWall: lda #$8F
        sta INIDISP
        lda #ACROSS*DOWN
        sta Left
        ldx #0
        stx Hit
        ldx #$6000+5*32+2
        stx Row
        ldx #0
        ldy #0
.row:   rep #$20
        lda Row
        sta VMADDL
        clc
        adc #32
        sta Row
        sep #$20
        lda #ACROSS
        sta Temp
.brick: tya                     ; each row's a colour
        lsr a
        inc a
        sta Wall,x
        asl a
        asl a
        sta Temp+1
        lda #1
        sta VMDATAL
        lda Temp+1
        sta VMDATAH
        lda #2
        sta VMDATAL
        lda Temp+1
        sta VMDATAH
        inx
        dec Temp
        bne .brick
        iny
        cpy #DOWN
        bne .row
        lda #$0F
        sta INIDISP
; The ball's on the bat.
NewBall: lda #1
        sta Held
        ldx #0
        stx GoX
        stx GoY
        ldx #112*256
        stx BatX
        rts

Buttons: lda Pressed+1
        bit #PAD_START>>8
        beq .same
        lda #1
        sta Playing
        jsr NewGame
.same:  lda Playing
        bne .person
        ; By itself: the bat goes where the ball's going to be, more or less.
        rep #$20
        lda BallX
        sec
        sbc #12*256
        sta BatX
        sep #$20
        lda Frame
        and #$3F
        bne .keep
        lda Held
        bne .off
.keep:  jmp Limit
.person: ldx #$0300
        stx Temp
        lda Pad+1
        bit #PAD_LEFT>>8
        beq .right
        rep #$20
        lda BatX
        sec
        sbc Temp
        sta BatX
        sep #$20
        lda Pad+1
.right: bit #PAD_RIGHT>>8
        beq .fire
        rep #$20
        lda BatX
        clc
        adc Temp
        sta BatX
        sep #$20
.fire:  lda Pressed+1
        and #(PAD_B|PAD_Y)>>8
        beq Limit
        lda Held
        beq Limit
.off:   stz Held                ; away it goes
        rep #$20
        lda Fast
        eor #$FFFF
        inc a
        sta GoY
        lda #$0100
        sta GoX
        sep #$20
        lda #1
        jsr Effect
Limit:  lda BatX+1
        cmp #16
        bcs .over
        ldx #16*256
        stx BatX
.over:  cmp #209
        bcc .fine
        ldx #208*256
        stx BatX
.fine:  rts

Ball:   lda Held
        beq .flying
        rep #$20                ; it sits in the middle
        lda BatX
        clc
        adc #12*256
        sta BallX
        lda #(BATLINE-8)*256
        sta BallY
        sep #$20
        rts
.flying: rep #$20               ; sideways, and then up or down: so it's plain which side it hit
        lda BallX
        clc
        adc GoX
        sta BallX
        sep #$20
        xba
        cmp #16
        bcs .far
        ldx #16*256
        bra .side
.far:   cmp #233
        bcc .try
        ldx #232*256
.side:  stx BallX
        jsr TurnX
        lda #1
        jsr Effect
.try:   jsr Brick
        bcc .up
        jsr TurnX
.up:    rep #$20
        lda BallY
        clc
        adc GoY
        sta BallY
        sep #$20
        xba
        cmp #32
        bcs .low
        ldx #32*256
        stx BallY
        jsr TurnY
        lda #1
        jsr Effect
.low:   jsr Brick
        bcc .bat
        jsr TurnY
.bat:   lda GoY+1
        bmi .done
        lda BallY+1
        cmp #BATLINE-7
        bcc .done
        cmp #BATLINE+4
        bcs .past
        lda BallX+1             ; over the bat?
        clc
        adc #7
        sec
        sbc BatX+1
        bcc .past
        cmp #39
        bcs .past
        ; Where it lands says which way it goes.
        rep #$20
        and #$FF
        sec
        sbc #19
        asl a
        asl a
        asl a
        asl a
        clc
        adc #8                  ; (Never quite straight up.)
        sta GoX
        lda #(BATLINE-8)*256
        sta BallY
        sep #$20
        jsr TurnY
        lda #1
        jsr Effect
.done:  rts
.past:  lda BallY+1
        cmp #232
        bcc .done
        lda #2
        jsr Effect
        jsr NewBall
        lda Playing
        beq .done
        dec Lives
        bne .done
        stz Playing             ; that's that
        rep #$20
        lda Score
        cmp Best
        bcc .worse
        sta Best
        sta.l Saved+4
.worse: sep #$20
        jmp NewGame

TurnX:  rep #$20
        lda GoX
        eor #$FFFF
        inc a
        sta GoX
        sep #$20
        rts
TurnY:  rep #$20
        lda GoY
        eor #$FFFF
        inc a
        sta GoY
        sep #$20
        rts

; Whether the middle of the ball's in a brick: carry if it was, and it isn't there any more.
Brick:  lda BallY+1
        clc
        adc #4
        sec
        sbc #FIRST
        bcc .no
        cmp #DOWN*8
        bcs .no
        lsr a
        lsr a
        lsr a
        sta WRMPYA
        sta Row
        stz Row+1
        lda #ACROSS
        sta WRMPYB
        lda BallX+1
        clc
        adc #4-16
        lsr a
        lsr a
        lsr a
        lsr a
        cmp #ACROSS
        bcs .no
        sta Temp
        stz Temp+1
        rep #$20
        lda RDMPYL
        clc
        adc Temp
        tax
        sep #$20
        lda Wall,x
        beq .no
        stz Wall,x
        rep #$20                ; the row's 32 along, and a brick's two
        lda Row
        asl a
        asl a
        asl a
        asl a
        asl a
        clc
        adc Temp
        adc Temp
        adc #$6000+5*32+2
        sta Hit
        lda Playing
        and #$FF
        beq .free
        sed                     ; (Counting in tens.)
        clc
        lda Score
        adc #$0010
        sta Score
        cld
.free:  sep #$20
        lda #3
        jsr Effect
        dec Left
        bne .more
        rep #$20                ; all gone: again, and faster
        lda Fast
        clc
        adc #$0040
        cmp #$0340
        bcs .top
        sta Fast
.top:   sep #$20
        jsr NewWall
.no:    clc
        rts
.more:  sec
        rts

; The bat's four characters, and the ball's one.
Show:   ldx #0
        stz Temp
        lda BatX+1
.each:  sta Sprites,x
        pha
        lda #BATLINE
        sta Sprites+1,x
        lda Temp
        sta Sprites+2,x
        inc Temp
        lda #$20
        sta Sprites+3,x
        pla
        clc
        adc #8
        inx
        inx
        inx
        inx
        cpx #16
        bne .each
        lda BallX+1
        sta Sprites+16
        lda BallY+1
        sta Sprites+17
        lda #4
        sta Sprites+18
        lda #$20
        sta Sprites+19
        rts

Blank:  ldx Hit
        beq .same
        stx VMADDL
        ldx #0
        stx VMDATAL
        stx VMDATAL
        stx Hit
.same:  lda #$20
        sta Style
        ldx #$6800+1*32+8
        ldy Score
        jsr Number
        ldx #$6800+1*32+18
        ldy Best
        jsr Number
        ldx #$6800+1*32+29
        stx VMADDL
        lda Lives
        jsr Digit
        lda Frame               ; the back drifts
        lsr a
        lsr a
        sta BG2HOFS
        stz BG2HOFS
        sta BG2VOFS
        stz BG2VOFS
        ldx #$6800+18*32+8      ; and the invitation goes when it's taken
        stx VMADDL
        lda Playing
        beq .ask
        ldx #16
        ldy #0
.wipe:  sty VMDATAL
        dex
        bne .wipe
        rts
.ask:   lda #$24
        sta Style
        ldx #Begins
        jmp Print

; Y as four digits, at X.
Number: stx VMADDL
        sty Temp
        lda Temp+1
        jsr .two
        lda Temp
.two:   pha
        lsr a
        lsr a
        lsr a
        lsr a
        jsr Digit
        pla
        and #15
Digit:  clc
        adc #'0'-32
        sta VMDATAL
        lda Style
        sta VMDATAH
        rts

Words:  db "SCORE 0000 BEST 0000 BALLS",0
Begins: db "START TO PLAY",0

Palette:
        rgb 0, $FFFFFF, $303040, 0, 0, $FFE080, $402020, 0, 0,0,0, $283058, $182040, $C0C8D8, $8890A8, $586078
        rgb 0, $FFB0B0, $F06060, $D83838, $902020, 0,0,0, 0,0,0,0,0,0,0,0
        rgb 0, $FFE0A0, $F8B848, $E09020, $A06010, 0,0,0, 0,0,0,0,0,0,0,0
        rgb 0, $C0FFC0, $70E070, $38B848, $187828, 0,0,0, 0,0,0,0,0,0,0,0
        rgb 0, $B8E0FF, $68A8F8, $3878D8, $184890, 0,0,0, 0,0,0,0,0,0,0,0
PaletteEnd:
ThingColours:
        rgb 0, $FFFFFF, $C8D0E0, $8890A8, $F06060, $A02828, $F0F0D0, $A8A078, 0,0,0,0,0,0,0,0

        include "lib/font.inc"
        include "lib/bricks.inc"
