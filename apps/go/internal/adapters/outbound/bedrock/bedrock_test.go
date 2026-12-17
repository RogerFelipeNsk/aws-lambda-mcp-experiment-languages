package bedrock

import (
	"context"
	"encoding/json"
	"strings"
	"testing"

	"github.com/aws/aws-sdk-go-v2/aws"
	"github.com/aws/aws-sdk-go-v2/service/bedrockruntime"
)

type fake struct {
	in   *bedrockruntime.InvokeModelInput
	dims int
}

func (f *fake) InvokeModel(_ context.Context, in *bedrockruntime.InvokeModelInput, _ ...func(*bedrockruntime.Options)) (*bedrockruntime.InvokeModelOutput, error) {
	f.in = in
	body, _ := json.Marshal(map[string]any{"embedding": make([]float32, f.dims), "inputTextTokenCount": 3})
	return &bedrockruntime.InvokeModelOutput{Body: body}, nil
}

func TestRequestBody(t *testing.T) {
	f := &fake{dims: 256}
	v, err := New(f, "amazon.titan-embed-text-v2:0", 256).Embed(t.Context(), "hello world")
	if err != nil || len(v) != 256 {
		t.Fatalf("%v %d", err, len(v))
	}
	if aws.ToString(f.in.ModelId) != "amazon.titan-embed-text-v2:0" || aws.ToString(f.in.ContentType) != "application/json" {
		t.Fatalf("%+v", f.in)
	}
	if got := string(f.in.Body); got != `{"inputText":"hello world","dimensions":256,"normalize":true}` {
		t.Fatalf("body %s", got)
	}
}

func TestWrongDims(t *testing.T) {
	_, err := New(&fake{dims: 1024}, "m", 256).Embed(t.Context(), "x")
	if err == nil || !strings.Contains(err.Error(), "1024") {
		t.Fatalf("err = %v", err)
	}
}
