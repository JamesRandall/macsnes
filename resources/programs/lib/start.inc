; What every one of these starts with: the machine set up from nothing,
; and what happens at each vertical blank.
;
; A program has `Main` to begin at, and `Blank` for whatever has to be done
; while nothing's being drawn. Both have an 8-bit A, and 16-bit X and Y.

Frame = $00                     ; goes up by 1, every frame
Pad = $02                       ; what's held
Pressed = $04                   ; what's just been pressed
EffectCount = $06
Ready = $07                     ; the picture's ready to be changed
Seed = $08
Sprites = $0200                 ; 128 of them: 544 bytes

PAD_B = $8000
PAD_Y = $4000
PAD_SELECT = $2000
PAD_START = $1000
PAD_UP = $0800
PAD_DOWN = $0400
PAD_LEFT = $0200
PAD_RIGHT = $0100
PAD_A = $0080
PAD_X = $0040
PAD_L = $0020
PAD_R = $0010

        org $8000
Start:  sei
        clc
        xce                     ; a proper 65816, please
        jml .fast|$800000       ; where the ROM's quick
.fast:  rep #$38
        ldx #$1FFF
        txs
        lda #0
        tcd
        sep #$20
        phk
        plb
        lda #$8F                ; nothing on the screen
        sta INIDISP
        stz NMITIMEN
        stz HDMAEN
        lda #1
        sta MEMSEL
        ldx #$2101
.clear: stz $0000,x             ; (Some want it twice.)
        stz $0000,x
        inx
        cpx #$2134
        bne .clear
        lda #$80
        sta VMAIN
        lda #$E0
        sta COLDATA
        lda #$30
        sta CGWSEL
        ; Memory
        ldx #0
        stx WMADDL
        stz WMADDH
        ldx #$8008              ; from the same place, to $2180
        stx DMAP0
        ldx #Zero
        stx A1T0L
        stz A1B0
        ldx #0
        stx DAS0L
        lda #1
        sta MDMAEN
        sta MDMAEN              ; and the other 64K
        ; Video memory
        stx VMADDL
        ldx #$1809
        stx DMAP0
        ldx #0
        stx DAS0L
        sta MDMAEN
        rep #$20
        lda #$1234
        sta Seed
        sep #$20
        jsr HideSprites
        jsr SoundStart
        jsr Main
.over:  wai                     ; (If it comes back, there's nothing more to do.)
        bra .over

Zero:   dw 0

; Shows the picture, and starts the vertical blanks.
Begin:  lda #$81
        sta NMITIMEN
        cli
        jsr Wait
        lda #$0F
        sta INIDISP
        rts

; Waits for the next vertical blank to have been.
Wait:   lda #1
        sta Ready
.wait:  wai
        lda Ready
        bne .wait
        rts

Nmi:    jml .fast|$800000
.fast:  rep #$30
        pha
        phx
        phy
        phb
        phk
        plb
        sep #$20
        lda RDNMI
        rep #$20
        inc Frame
        sep #$20
        lda Ready
        beq .late
        ldx #0
        stx OAMADDL
        ldx #$0400
        stx DMAP7
        ldx #Sprites
        stx A1T7L
        stz A1B7
        ldx #544
        stx DAS7L
        lda #$80
        sta MDMAEN
        jsr Blank
.pads:  lda HVBJOY
        lsr a
        bcs .pads
        rep #$20
        lda Pad
        eor #$FFFF
        sta Pressed
        lda JOY1L
        sta Pad
        and Pressed
        sta Pressed
        sep #$20
        stz Ready
.late:  rep #$30
        plb
        ply
        plx
        pla
Brk:    rti
        a8                      ; (What follows isn't what that was left as.)

; Puts every sprite where it can't be seen.
HideSprites:
        ldx #0
        lda #$F0
.each:  sta Sprites+1,x
        inx
        inx
        inx
        inx
        cpx #512
        bne .each
        ldx #31
.high:  stz Sprites+512,x
        dex
        bpl .high
        rts

; Copies Y bytes from X (in this bank) to video memory, wherever VMADD is.
Copy:   stx A1T0L
        sty DAS0L
        phk
        pla
        sta A1B0
        ldx #$1801
        stx DMAP0
        lda #1
        sta MDMAEN
        rts

; Copies Y bytes from X to the palette, from colour A.
Colours: sta CGADD
        stx A1T0L
        sty DAS0L
        phk
        pla
        sta A1B0
        ldx #$2200
        stx DMAP0
        lda #1
        sta MDMAEN
        rts

; Writes the text at X to the map, wherever VMADD is, until a 0. `Style` is the rest of each word.
Style = $0A
Print:  lda $0000,x
        beq .end
        sec
        sbc #32
        sta VMDATAL
        lda Style
        sta VMDATAH
        inx
        bra Print
.end:   rts

; Another number that can't be guessed, in A.
Random: rep #$20
        lda Seed
        lsr a
        bcc .even
        eor #$B400
.even:  sta Seed
        sep #$20
        rts
