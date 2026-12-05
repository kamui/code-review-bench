package main

import (
	"fmt"

	oldproto "github.com/golang/protobuf/proto"
	"google.golang.org/grpc/codes"
	"google.golang.org/grpc/encoding"
	_ "google.golang.org/grpc/encoding/proto"
	"google.golang.org/grpc/status"
	"google.golang.org/protobuf/protoadapt"
)

type LegacyMessage struct {
	Text string `protobuf:"bytes,1,opt,name=text,proto3" json:"text,omitempty"`
}

func (m *LegacyMessage) Reset() { *m = LegacyMessage{} }
func (m *LegacyMessage) String() string { return oldproto.CompactTextString(m) }
func (*LegacyMessage) ProtoMessage() {}

func main() {
	oldproto.RegisterType((*LegacyMessage)(nil), "review.LegacyMessage")
	m := &LegacyMessage{Text: "legacy"}
	b, err := oldproto.Marshal(m)
	fmt.Printf("old proto marshal: bytes=%x err=%v\n", b, err)
	oldOut := new(LegacyMessage)
	err = oldproto.Unmarshal(b, oldOut)
	fmt.Printf("old proto unmarshal: text=%q err=%v\n", oldOut.Text, err)
	c := encoding.GetCodec("proto")
	_, err = c.Marshal(m)
	fmt.Printf("head codec marshal: err=%v\n", err)
	err = c.Unmarshal(b, new(LegacyMessage))
	fmt.Printf("head codec unmarshal: err=%v\n", err)
	s, err := status.New(codes.Internal, "test").WithDetails(m)
	fmt.Printf("status WithDetails: err=%v\n", err)
	detail := s.Details()[0]
	_, isOriginalType := detail.(*LegacyMessage)
	fmt.Printf("status Details: type=%T original=%v\n", detail, isOriginalType)
	adapted := protoadapt.MessageV1Of(detail.(protoadapt.MessageV2))
	fmt.Printf("adapted Details: type=%T value=%v\n", adapted, adapted)
}
