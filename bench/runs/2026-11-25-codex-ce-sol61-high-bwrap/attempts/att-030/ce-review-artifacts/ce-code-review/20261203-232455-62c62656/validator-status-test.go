package status_test
import (
 "testing"
 "github.com/golang/protobuf/ptypes"
 "google.golang.org/grpc/codes"
 "google.golang.org/grpc/status"
 legacy "google.golang.org/grpc/reflection/grpc_testing_not_regenerate"
 "google.golang.org/protobuf/protoadapt"
 "google.golang.org/protobuf/proto"
)
func TestValidatorLegacyStatusDetails(t *testing.T) {
 input := &legacy.SearchRequestV3{Query: "q"}
 s, err := status.New(codes.Internal,"x").WithDetails(input)
 if err!=nil {t.Fatal(err)}
 ds:=s.Details()
 if len(ds)!=1 {t.Fatalf("details=%v",ds)}
 if _,ok:=ds[0].(*legacy.SearchRequestV3); ok {t.Fatalf("expected changed concrete type, got %T",ds[0])}
 var prior ptypes.DynamicAny
 if err:=ptypes.UnmarshalAny(s.Proto().Details[0],&prior);err!=nil {t.Fatal(err)}
 restored,ok:=prior.Message.(*legacy.SearchRequestV3)
 if !ok || restored.Query!="q" {t.Fatalf("prior result=%T %v",prior.Message,prior.Message)}
 unwrapped:=protoadapt.MessageV1Of(ds[0].(proto.Message))
 if restored,ok:=unwrapped.(*legacy.SearchRequestV3); !ok || restored.Query!="q" {t.Fatalf("unwrapped=%T %v",unwrapped,unwrapped)}
 t.Logf("input=%T previous DynamicAny=%T current Details=%T adapted=%T", input,prior.Message,ds[0],unwrapped)
}
